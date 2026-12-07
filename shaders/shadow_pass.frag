#version 100
precision highp float;

varying float v_depth;

void main() {
    // Pack the light-space depth into RGBA8 with 24-bit precision, so the
    // terrain shader can sample a regular colour texture instead of a depth
    // attachment (which is not portable across GL/GLES backends).
    float d = clamp(v_depth, 0.0, 1.0);
    vec4 enc = vec4(1.0, 255.0, 65025.0, 16581375.0) * d;
    enc = fract(enc);
    enc -= enc.yzww * vec4(1.0 / 255.0, 1.0 / 255.0, 1.0 / 255.0, 0.0);
    gl_FragColor = enc;
}
