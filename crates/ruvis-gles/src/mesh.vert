#version 300 es
precision highp float;
layout(location=0) in vec4 a;
layout(location=1) in vec4 b;
layout(location=2) in vec4 c;
layout(location=3) in vec4 ink;
uniform vec2 viewport;
out highp float distancePx;
flat out vec4 tint;
void main(){
    vec3 vertex = (gl_VertexID==0 ? a : gl_VertexID==1 ? b : c).xyz;
    gl_Position=vec4(vertex.xy*(vec2(2.,-2.)/viewport)+vec2(-1.,sign(viewport.y)),0.,1.);
    distancePx=vertex.z;
    tint=ink;
}
