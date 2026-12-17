#version 300 es
precision highp float;
in highp float distancePx;
flat in vec4 tint;
out vec4 color;
void main(){
    vec2 slope=vec2(dFdx(distancePx),dFdy(distancePx));
    color=tint*clamp(.5+distancePx/max(length(slope),1.e-6),0.,1.);
}
