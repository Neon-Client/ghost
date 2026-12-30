fn main() {
    neon_render_shader::build(&[
        "assets/shaders/lines.wgsl",
        "assets/shaders/jfa.wgsl",
        "assets/shaders/glow.wgsl",
    ]);
}
