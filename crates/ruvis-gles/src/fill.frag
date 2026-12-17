#version 300 es
precision highp float;
in float factor;
flat in vec4 startColor;
flat in vec4 endColor;
out vec4 color;
void main(){
    color=mix(startColor,endColor,clamp(factor,0.,1.));
}
