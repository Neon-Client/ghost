use crate::{Color, FontSet};

#[derive(Clone, Copy, Debug)]
pub struct SvgLayer {
    pub band_offset: u32,
    pub top: [u8; 3],
    pub bottom: [u8; 3],
    pub start: f32,
    pub end: f32,
}

#[derive(Clone, Copy)]
enum Token {
    Command(char),
    Number(f32),
}

pub fn parse_svg(svg: &str, view: f32, fonts: &mut FontSet) -> Vec<SvgLayer> {
    let mut parsed = Vec::new();

    for path in svg.split("<path").skip(1) {
        let Some(data) = attribute(path, "d") else {
            continue;
        };
        let gradient = attribute(path, "fill")
            .and_then(|fill| fill.strip_prefix("url(#"))
            .and_then(|fill| fill.strip_suffix(')'));
        let Some((top, bottom, start, end)) = gradient.and_then(|id| gradient_paint(svg, id))
        else {
            continue;
        };
        let outline = parse_path(data, view);

        parsed.push((outline, top, bottom, start / view, end / view));
    }

    let [dx, dy] = center_offset(parsed.iter().map(|(outline, ..)| outline.as_slice()));
    let mut layers = Vec::with_capacity(parsed.len());

    for (mut outline, top, bottom, start, end) in parsed {
        for segment in &mut outline {
            for point in segment {
                point[0] += dx;
                point[1] += dy;
            }
        }

        layers.push(SvgLayer {
            band_offset: fonts.add_outline(&outline),
            top,
            bottom,
            start: start + dy,
            end: end + dy,
        });
    }

    layers
}

fn gradient_paint(svg: &str, id: &str) -> Option<([u8; 3], [u8; 3], f32, f32)> {
    let opening = format!("<linearGradient id=\"{id}\"");
    let start = svg.find(&opening)?;
    let body = &svg[start..];
    let body = &body[..body.find("</linearGradient>")?];
    let header = &body[..body.find('>')?];
    let stops: Vec<[u8; 3]> = body
        .split("stop-color=\"")
        .skip(1)
        .filter_map(|stop| stop.split('"').next())
        .filter_map(|color| match color {
            "white" => Some([255; 3]),
            "black" => Some([0; 3]),
            hex => Color::from_hex(hex).map(|c| {
                let [r, g, b, _] = c.to_array();

                [r, g, b]
            }),
        })
        .collect();
    let first = *stops.first()?;
    let last = *stops.last()?;
    let y1: f32 = attribute(header, "y1")?.parse().ok()?;
    let y2: f32 = attribute(header, "y2")?.parse().ok()?;

    if y1 <= y2 {
        Some((first, last, y1, y2))
    } else {
        Some((last, first, y2, y1))
    }
}

fn center_offset<'a>(outlines: impl IntoIterator<Item = &'a [[[f32; 2]; 4]]>) -> [f32; 2] {
    let mut min = [f32::INFINITY; 2];
    let mut max = [f32::NEG_INFINITY; 2];

    for outline in outlines {
        for &segment in outline {
            for axis in 0..2 {
                let [low, high] = cubic_bounds([
                    segment[0][axis],
                    segment[1][axis],
                    segment[2][axis],
                    segment[3][axis],
                ]);

                min[axis] = min[axis].min(low);
                max[axis] = max[axis].max(high);
            }
        }
    }

    if !min[0].is_finite() || !min[1].is_finite() {
        return [0.0; 2];
    }

    [0.5 - (min[0] + max[0]) * 0.5, 0.5 - (min[1] + max[1]) * 0.5]
}

fn cubic_bounds([p0, p1, p2, p3]: [f32; 4]) -> [f32; 2] {
    let mut low = p0.min(p3);
    let mut high = p0.max(p3);
    let a = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
    let b = 2.0 * (p0 - 2.0 * p1 + p2);
    let c = p1 - p0;
    let eval = |t: f32| {
        let u = 1.0 - t;
        u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3
    };

    let mut include = |t: f32| {
        if t > 0.0 && t < 1.0 {
            let value = eval(t);

            low = low.min(value);
            high = high.max(value);
        }
    };

    if a.abs() < 1e-6 {
        if b.abs() >= 1e-6 {
            include(-c / b);
        }
    } else {
        let discriminant = b * b - 4.0 * a * c;

        if discriminant >= 0.0 {
            let root = discriminant.sqrt();

            include((-b + root) / (2.0 * a));
            include((-b - root) / (2.0 * a));
        }
    }

    [low, high]
}

fn attribute<'a>(element: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let start = element.find(&key)? + key.len();

    element[start..].split('"').next()
}

fn parse_path(data: &str, view: f32) -> Vec<[[f32; 2]; 4]> {
    let mut tokens = Vec::new();
    let mut number = String::new();

    for character in data.chars() {
        if character.is_ascii_alphabetic() {
            flush(&mut number, &mut tokens);
            tokens.push(Token::Command(character));
        } else if character == '-' && !number.is_empty() && !number.ends_with('e') {
            flush(&mut number, &mut tokens);
            number.push(character);
        } else if character.is_ascii_digit() || matches!(character, '.' | '-' | 'e') {
            if character == '.' && number.contains('.') {
                flush(&mut number, &mut tokens);
            }

            number.push(character);
        } else {
            flush(&mut number, &mut tokens);
        }
    }

    flush(&mut number, &mut tokens);

    let mut segments = Vec::new();
    let mut current = [0.0f32; 2];
    let mut start = [0.0f32; 2];
    let mut command = 'M';
    let mut index = 0;
    let scale = |point: [f32; 2]| [point[0] / view, point[1] / view];
    let line = |from: [f32; 2], to: [f32; 2]| {
        let third = |amount: f32| {
            [
                from[0] + (to[0] - from[0]) * amount,
                from[1] + (to[1] - from[1]) * amount,
            ]
        };

        [
            scale(from),
            scale(third(1.0 / 3.0)),
            scale(third(2.0 / 3.0)),
            scale(to),
        ]
    };

    while index < tokens.len() {
        if let Token::Command(next) = tokens[index] {
            command = next;
            index += 1;

            if command == 'Z' || command == 'z' {
                if current != start {
                    segments.push(line(current, start));
                }

                current = start;
            }

            continue;
        }

        let mut take = || {
            let value = match tokens.get(index) {
                Some(Token::Number(value)) => *value,
                _ => 0.0,
            };

            index += 1;

            value
        };

        match command {
            'M' => {
                current = [take(), take()];
                start = current;
                command = 'L';
            }

            'L' => {
                let to = [take(), take()];

                segments.push(line(current, to));
                current = to;
            }

            'H' => {
                let to = [take(), current[1]];

                segments.push(line(current, to));
                current = to;
            }

            'V' => {
                let to = [current[0], take()];

                segments.push(line(current, to));
                current = to;
            }

            'C' => {
                let first = [take(), take()];
                let second = [take(), take()];
                let to = [take(), take()];

                segments.push([scale(current), scale(first), scale(second), scale(to)]);
                current = to;
            }

            _ => index += 1,
        }
    }

    segments
}

fn flush(number: &mut String, tokens: &mut Vec<Token>) {
    if let Ok(value) = number.parse() {
        tokens.push(Token::Number(value));
    }

    number.clear();
}
