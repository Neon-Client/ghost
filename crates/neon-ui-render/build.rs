fn main() {
    neon_render_shader::build(&["assets/shaders/ui.wgsl", "assets/shaders/blur.wgsl"]);
}
