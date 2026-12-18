#version 300 es
precision highp float;
layout(location=0) in vec4 clipBox;
layout(location=1) in vec4 bounds;
layout(location=2) in vec4 first;
layout(location=3) in vec4 last;
layout(location=4) in vec4 gradient;
layout(location=5) in vec4 corners;
layout(location=6) in vec4 stroke;
layout(location=7) in vec4 params;
layout(location=8) in vec4 extra;
uniform vec2 viewport;
out vec2 pixel;
flat out vec4 box;
flat out vec4 c0;
flat out vec4 c1;
flat out vec4 axis;
flat out vec4 radii;
flat out vec4 border;
flat out vec4 mode;
flat out vec4 data;
#ifdef RUVIS_WEBGL
layout(location=9) in vec2 corner;
#endif
void main() {
#ifdef RUVIS_WEBGL
    vec2 t = corner;
#else
    vec2 t = vec2(float(gl_VertexID & 1),float(gl_VertexID >> 1));
#endif
    pixel = mix(clipBox.xy,clipBox.zw,t);
    gl_Position = vec4(pixel / viewport * vec2(2.,-2.) + vec2(-1.,sign(viewport.y)),0.,1.);
    box=bounds; c0=first; c1=last; axis=gradient;
    radii=corners; border=stroke; mode=params; data=extra;
}
