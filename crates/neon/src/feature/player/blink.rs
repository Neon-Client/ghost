use std::time::{Duration, Instant};

use jni::Env;
use neon_sdk::{Aabb, InboundPacketKind, Minecraft, ReceivePacket, SdkError, SendPacket};
use neon_ui::Color;

use crate::{
    feature::{
        Category, ColorPicker, Feature, Listed, Metadata, MultiChoice, NumberRange, Toggle, Unit,
        WorldFrame,
    },
    game::lag::{self, Delayer, Direction},
    options,
    render::Scene,
    settings,
};

options! {
    pub enum Traffic {
        Outgoing = "Outgoing",
        Incoming = "Incoming",
    }
}

pub struct BlinkFeature {
    traffic: MultiChoice<Traffic>,
    pulse: Toggle,
    pulse_delay: NumberRange<f64>,
    show_server_position: Toggle,
    position_color: ColorPicker,
    next_pulse: Option<Instant>,
}

impl BlinkFeature {
    pub fn new() -> Self {
        Self {
            traffic: MultiChoice::new("traffic", "Packets", &[Traffic::Outgoing])
                .description(
                    "Which packets to hold: the ones you send, the ones you receive, or both",
                )
                .required(),
            pulse: Toggle::new("pulse", "Pulse", false).description(
                "Send the held packets every pulse delay. Off: they are only sent when Blink is \
                 turned off",
            ),
            pulse_delay: NumberRange::new(
                "pulse_delay",
                "Pulse delay",
                50.0..=5000.0,
                [500.0, 800.0],
            )
            .step(10.0)
            .unit(Unit::Milliseconds),
            show_server_position: Toggle::new("show_server_position", "Show server position", true),
            position_color: ColorPicker::new("position_color", "Position color", Color::WHITE),
            next_pulse: None,
        }
    }

    fn pulse_interval(&self) -> Duration {
        Duration::from_secs_f64(self.pulse_delay.sample().max(0.0) / 1000.0)
    }

    fn release_deselected(&self) {
        for (traffic, direction) in DIRECTIONS {
            if !self.traffic.contains(traffic) && lag::is_holding(direction, Delayer::Blink) {
                lag::release(direction, Delayer::Blink);
            }
        }
    }

    fn update_pulse(&mut self) {
        if !self.pulse.get() {
            self.next_pulse = None;

            return;
        }

        let now = Instant::now();
        let Some(due) = self.next_pulse else {
            self.next_pulse = Some(now + self.pulse_interval());

            return;
        };

        if now >= due {
            release_all();
            self.next_pulse = Some(now + self.pulse_interval());
        }
    }
}

impl Feature for BlinkFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "blink",
            name: "Blink",
            category: Category::Player,
            description: "Chokes packets",
        }
    }

    fn suffix(&self) -> Option<String> {
        self.pulse.get().then(|| {
            let [low, high] = self.pulse_delay.ends();

            if low == high {
                format!("{low:.0}ms")
            } else {
                format!("{low:.0}-{high:.0}ms")
            }
        })
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        let pulse = self.pulse.get();
        let show = self.show_server_position.get();
        let outgoing = self.traffic.contains(Traffic::Outgoing);

        settings![
            self.traffic,
            self.pulse,
            self.pulse_delay => pulse,
            self.show_server_position => outgoing,
            self.position_color => outgoing && show,
        ]
    }

    fn on_send_packet(&mut self, env: &mut Env, event: &mut SendPacket) -> Result<(), SdkError> {
        if !self.traffic.contains(Traffic::Outgoing) || Minecraft::get(env)?.player(env)?.is_none()
        {
            return Ok(());
        }

        self.update_pulse();
        lag::hold_outbound(Delayer::Blink, event);

        Ok(())
    }

    fn on_receive_packet(
        &mut self,
        env: &mut Env,
        event: &mut ReceivePacket,
    ) -> Result<(), SdkError> {
        if !self.traffic.contains(Traffic::Incoming)
            || matches!(
                event.kind,
                InboundPacketKind::Join | InboundPacketKind::Setback
            )
            || Minecraft::get(env)?.player(env)?.is_none()
        {
            return Ok(());
        }

        self.update_pulse();
        lag::hold_inbound(Delayer::Blink, event);

        Ok(())
    }

    fn on_frame(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.release_deselected();
        self.update_pulse();

        Ok(())
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.next_pulse = None;
        release_all();

        Ok(())
    }

    fn on_render_world(
        &mut self,
        env: &mut Env,
        frame: &WorldFrame,
        scene: &mut Scene,
    ) -> Result<(), SdkError> {
        if !self.show_server_position.get()
            || !self.traffic.contains(Traffic::Outgoing)
            || !lag::is_holding(Direction::Outbound, Delayer::Blink)
        {
            return Ok(());
        }

        let Some(position) = lag::sent_position() else {
            return Ok(());
        };

        let bounds = Aabb::around(position, frame.local.size(env)?);

        scene
            .cuboid(
                [bounds.min.x, bounds.min.y, bounds.min.z],
                [bounds.max.x, bounds.max.y, bounds.max.z],
            )
            .color(self.position_color.get())
            .draw();

        Ok(())
    }
}

const DIRECTIONS: [(Traffic, Direction); 2] = [
    (Traffic::Outgoing, Direction::Outbound),
    (Traffic::Incoming, Direction::Inbound),
];

fn release_all() {
    for (_, direction) in DIRECTIONS {
        lag::release(direction, Delayer::Blink);
    }
}
