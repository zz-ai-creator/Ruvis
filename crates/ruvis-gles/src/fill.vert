#version 300 es
precision highp float;
layout(location=0) in vec4 clipBox;
layout(location=1) in vec4 bounds;
layout(location=2) in vec4 first;
layout(location=3) in vec4 last;
layout(location=4) in vec4 gradient;
layout(location=7) in vec4 params;
uniform vec2 viewport;
out float factor;
flat out vec4 startColor;
flat out vec4 endColor;
void main(){
    vec2 corner=vec2(float(gl_VertexID & 1),float(gl_VertexID >> 1));
    vec2 p=mix(clipBox.xy,clipBox.zw,corner);
    gl_Position=vec4(p/viewport*vec2(2.,-2.)+vec2(-1.,sign(viewport.y)),0.,1.);
    vec2 size=bounds.zw-bounds.xy;
    vec2 axis=(gradient.zw-gradient.xy)*size;
    factor=dot(p-bounds.xy-gradient.xy*size,axis)/max(dot(axis,axis),1.e-20);
    startColor=first*params.y;
    endColor=last*params.y;
}
