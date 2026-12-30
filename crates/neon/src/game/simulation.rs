use jni::Env;
use neon_sdk::{Aabb, Entity, Level, Movement, SdkError, Vec3, horizontal_basis};

pub struct PlayerSimulation {
    movement: Movement,
    legacy: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Axis {
    X,
    Y,
    Z,
}

impl PlayerSimulation {
    pub fn new(movement: Movement, legacy: bool) -> Self {
        Self { movement, legacy }
    }

    pub fn movement(&self) -> Movement {
        self.movement
    }

    pub fn eye(&self) -> Vec3 {
        self.movement.position + Axis::Y.vector(f64::from(self.movement.eye_height))
    }

    pub fn step(&mut self, env: &mut Env, level: &Level, player: &Entity) -> Result<(), SdkError> {
        self.settle();
        self.jump();

        let friction = if self.movement.on_ground {
            level.friction(env, self.movement.position)?
        } else {
            1.0
        };
        let acceleration = if self.movement.on_ground {
            self.movement.speed * 0.21600002 / friction.powi(3)
        } else if self.movement.sprinting {
            0.026
        } else {
            0.02
        };

        self.accelerate(f64::from(acceleration));
        self.travel(env, level, player)?;

        let drag = f64::from(friction * 0.91);
        let velocity = &mut self.movement.velocity;

        velocity.x *= drag;
        velocity.y = (velocity.y - 0.08) * 0.98;
        velocity.z *= drag;

        Ok(())
    }

    fn settle(&mut self) {
        let movement = &mut self.movement;
        let velocity = &mut movement.velocity;

        if movement.jump_delay > 0 {
            movement.jump_delay -= 1;
        }

        if self.legacy {
            for component in [&mut velocity.x, &mut velocity.y, &mut velocity.z] {
                if component.abs() < 0.005 {
                    *component = 0.0;
                }
            }

            return;
        }

        if velocity.horizontal_length_squared() < 9.0E-6 {
            velocity.x = 0.0;
            velocity.z = 0.0;
        }

        if velocity.y.abs() < 0.003 {
            velocity.y = 0.0;
        }
    }

    fn jump(&mut self) {
        let movement = &mut self.movement;

        if !movement.jumping {
            movement.jump_delay = 0;
            return;
        }

        if !movement.on_ground || movement.jump_delay != 0 {
            return;
        }

        let power = f64::from(movement.jump_power);

        movement.velocity.y = if self.legacy {
            power
        } else {
            power.max(movement.velocity.y)
        };
        movement.jump_delay = 10;

        if movement.sprinting {
            let (sin, cos) = horizontal_basis(movement.yaw);

            movement.velocity.x -= sin * 0.2;
            movement.velocity.z += cos * 0.2;
        }
    }

    fn accelerate(&mut self, acceleration: f64) {
        let movement = &mut self.movement;
        let strafe = f64::from(movement.strafe);
        let forward = f64::from(movement.forward);

        let length = strafe * strafe + forward * forward;
        let threshold = if self.legacy { 1.0E-4 } else { 1.0E-7 };

        if length < threshold {
            return;
        }

        let scale = acceleration / length.sqrt().max(1.0);
        let (sin, cos) = horizontal_basis(movement.yaw);

        movement.velocity.x += (strafe * cos - forward * sin) * scale;
        movement.velocity.z += (forward * cos + strafe * sin) * scale;
    }

    fn travel(&mut self, env: &mut Env, level: &Level, player: &Entity) -> Result<(), SdkError> {
        let movement = &mut self.movement;
        let bounds = Aabb::around(movement.position, movement.size);
        let step_height = f64::from(movement.step_height);
        let drop = if self.legacy { 1.0 } else { step_height };
        let mut wanted = movement.velocity;

        let area = bounds
            .stretch(wanted)
            .stretch(Axis::Y.vector(step_height))
            .stretch(Axis::Y.vector(-drop));
        let obstacles = level.collisions(env, player, area)?;

        if movement.on_ground && movement.sneaking {
            wanted = back_off_edge(&obstacles, bounds, wanted, drop);
        }

        let mut moved = collide(&obstacles, bounds, wanted, self.legacy);

        let blocked = moved.x != wanted.x || moved.z != wanted.z;
        let landing = movement.on_ground || (moved.y != wanted.y && wanted.y < 0.0);

        if step_height > 0.0 && blocked && landing {
            let stepped = step_up(&obstacles, bounds, wanted, step_height, self.legacy);

            if stepped.horizontal_length_squared() > moved.horizontal_length_squared() {
                moved = stepped;
            }
        }

        movement.position = movement.position + moved;
        movement.on_ground = moved.y != wanted.y && wanted.y < 0.0;

        if moved.x != wanted.x {
            movement.velocity.x = 0.0;
        }

        if moved.y != wanted.y {
            movement.velocity.y = 0.0;
        }

        if moved.z != wanted.z {
            movement.velocity.z = 0.0;
        }

        Ok(())
    }
}

impl Axis {
    fn of(self, vector: Vec3) -> f64 {
        match self {
            Self::X => vector.x,
            Self::Y => vector.y,
            Self::Z => vector.z,
        }
    }

    fn vector(self, length: f64) -> Vec3 {
        match self {
            Self::X => Vec3 {
                x: length,
                ..Vec3::ZERO
            },
            Self::Y => Vec3 {
                y: length,
                ..Vec3::ZERO
            },
            Self::Z => Vec3 {
                z: length,
                ..Vec3::ZERO
            },
        }
    }

    fn clip(self, obstacle: Aabb, bounds: Aabb, distance: f64) -> f64 {
        let overlapping = [Self::X, Self::Y, Self::Z]
            .into_iter()
            .filter(|&axis| axis != self)
            .all(|axis| {
                axis.of(obstacle.max) > axis.of(bounds.min)
                    && axis.of(obstacle.min) < axis.of(bounds.max)
            });

        if !overlapping {
            return distance;
        }

        if distance > 0.0 && self.of(bounds.max) <= self.of(obstacle.min) {
            return distance.min(self.of(obstacle.min) - self.of(bounds.max));
        }

        if distance < 0.0 && self.of(bounds.min) >= self.of(obstacle.max) {
            return distance.max(self.of(obstacle.max) - self.of(bounds.min));
        }

        distance
    }
}

fn clip(obstacles: &[Aabb], bounds: Aabb, axis: Axis, distance: f64) -> f64 {
    obstacles.iter().fold(distance, |distance, &obstacle| {
        axis.clip(obstacle, bounds, distance)
    })
}

fn collide(obstacles: &[Aabb], bounds: Aabb, wanted: Vec3, legacy: bool) -> Vec3 {
    let mut moved = Axis::Y.vector(clip(obstacles, bounds, Axis::Y, wanted.y));

    let mut bounds = bounds.offset(moved);
    let order = if !legacy && wanted.x.abs() < wanted.z.abs() {
        [Axis::Z, Axis::X]
    } else {
        [Axis::X, Axis::Z]
    };

    for axis in order {
        let offset = axis.vector(clip(obstacles, bounds, axis, axis.of(wanted)));

        bounds = bounds.offset(offset);
        moved = moved + offset;
    }

    moved
}

fn step_up(obstacles: &[Aabb], bounds: Aabb, wanted: Vec3, height: f64, legacy: bool) -> Vec3 {
    let raised = Axis::Y.vector(clip(obstacles, bounds, Axis::Y, height));
    let across = collide(
        obstacles,
        bounds.offset(raised),
        Vec3 { y: 0.0, ..wanted },
        legacy,
    );

    let settled = Axis::Y.vector(clip(
        obstacles,
        bounds.offset(raised + across),
        Axis::Y,
        -raised.y,
    ));

    raised + across + settled
}

fn back_off_edge(obstacles: &[Aabb], bounds: Aabb, wanted: Vec3, drop: f64) -> Vec3 {
    let supported = |x: f64, z: f64| {
        let below = bounds.offset(Vec3 { x, y: -drop, z });

        obstacles.iter().any(|obstacle| obstacle.intersects(below))
    };
    let shrink = |value: f64| {
        if value.abs() <= 0.05 {
            0.0
        } else {
            value - 0.05 * value.signum()
        }
    };

    let mut x = wanted.x;
    let mut z = wanted.z;

    while x != 0.0 && !supported(x, 0.0) {
        x = shrink(x);
    }

    while z != 0.0 && !supported(0.0, z) {
        z = shrink(z);
    }

    while x != 0.0 && z != 0.0 && !supported(x, z) {
        x = shrink(x);
        z = shrink(z);
    }

    Vec3 { x, z, ..wanted }
}
