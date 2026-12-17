#version 300 es
precision highp float;
precision highp sampler2D;
in vec2 pixel;
flat in vec4 box;
flat in vec4 c0;
flat in vec4 c1;
flat in vec4 axis;
flat in vec4 radii;
flat in vec4 border;
flat in vec4 mode;
flat in vec4 data;
uniform sampler2D source;
out vec4 color;

float distanceToEdges(vec2 p,vec4 edges,vec4 corners) {
    vec2 halfSize = (edges.zw-edges.xy)*.5;
    vec2 q = p-edges.xy-halfSize;
    float r = q.y<0. ? (q.x<0.?corners.x:corners.y) : (q.x<0.?corners.w:corners.z);
    r = min(r,min(halfSize.x,halfSize.y));
    vec2 v=abs(q)-halfSize+r;
    return min(max(v.x,v.y),0.)+length(max(v,vec2(0.)))-r;
}
float distanceToBox(vec2 p){return distanceToEdges(p,box,radii);}
void main(){
    float opacity=mode.y;
    if(mode.x==1.) {
        color=texelFetch(source,ivec2(floor(pixel-box.xy+data.xy)),0)*opacity;
        return;
    }
    float d=mode.x==0. && mode.z==0. && all(equal(radii,vec4(0.))) ? -1. : distanceToBox(pixel);
    float coverage=clamp(.5-d,0.,1.);
    if(mode.x==3.) {
        ivec2 xy=ivec2(floor(pixel-data.xy));
        xy.y=int(data.z)-1-xy.y;
        float a=1.-opacity*(mode.w>0.?coverage:1.);
        color=vec4(texelFetch(source,xy,0).rgb*a,a);
        return;
    }
    if(mode.x==2.) {
        float a=clamp(.5-(distanceToBox(pixel-data.xy)-data.w)/max(1.,2.*data.z),0.,1.);
        color=d<0.?vec4(0.):c0*(a*a*(3.-2.*a))*opacity;
        return;
    }
    vec2 size=box.zw-box.xy;
    vec2 v=(axis.zw-axis.xy)*size;
    float t=clamp(dot(pixel-box.xy-axis.xy*size,v)/max(dot(v,v),1.e-20),0.,1.);
    vec4 fill=mix(c0,c1,t)*coverage;
    float insideCoverage=clamp(.5-d-mode.z,0.,1.);
    if(any(greaterThan(data,vec4(0.)))) {
        vec4 innerBox=vec4(box.xy+data.xy,box.zw-data.zw);
        vec4 corners=max(vec4(0.),radii-max(data.xzzx,data.yyww));
        insideCoverage=any(greaterThanEqual(innerBox.xy,innerBox.zw)) ? 0. :
            clamp(.5-max(d,distanceToEdges(pixel,innerBox,corners)),0.,1.);
    }
    vec4 edge=border*(coverage-insideCoverage);
    color=(edge+fill*(1.-edge.a))*opacity;
}
