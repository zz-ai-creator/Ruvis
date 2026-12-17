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
uniform vec2 viewport;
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
float shadowCoverage(float distancePx,float blur){
    if(blur==0.) return clamp(.5-distancePx,0.,1.);
    float x=abs(distancePx)*sqrt(2.)/blur;
    float t=1./(1.+.3275911*x);
    float tail=.5*t*(.2548296+t*(-.28449672+t*(1.4214138+t*(-1.4531521+t*1.0614054))))*exp(-x*x);
    return distancePx<0.?1.-tail:tail;
}
void main(){
    float opacity=mode.y;
    if(mode.x==1. || mode.x==4.) {
        color=texelFetch(source,ivec2(floor(pixel-box.xy+data.xy)),0)*opacity;
        return;
    }
    float d=mode.x==0. && mode.z==0. && all(equal(radii,vec4(0.))) ? -1. : distanceToBox(pixel);
    float coverage=clamp(.5-d,0.,1.);
    if(mode.x==3.) {
        ivec2 xy=ivec2(floor(pixel-data.xy));
        if(viewport.y>0.) xy.y=int(data.z)-1-xy.y;
        float a=1.-opacity*(mode.w>0.?coverage:1.);
        color=vec4(texelFetch(source,xy,0).rgb*a,a);
        return;
    }
    if(mode.x==2.) {
        float a=shadowCoverage(distanceToBox(pixel-data.xy)-data.w,data.z);
        color=d<0.?vec4(0.):c0*a*opacity;
        return;
    }
    vec4 ink=border;
    if(mode.w>0.) {
        vec2 center=floor(pixel)+vec2(.5);
        vec4 dist=vec4(center.y-box.y,box.z-center.x,box.w-center.y,center.x-box.x);
        vec4 widths=data.yzwx;
        vec4 inks[4]=vec4[4](c0,c1,axis,border);
        int order[4]=int[4](0,2,1,3);
        float nearest=1.e30, nextDist=1.e30;
        int side=0, second=0;
        for(int k=0;k<4;k++){
            int i=order[k];
            if(widths[i]==0.) continue;
            float u=dist[i]/widths[i];
            if(u<=nearest) {
                nextDist=nearest;second=side;
                nearest=u;side=i;
            } else if(u<nextDist){nextDist=u;second=i;}
        }
        ink=inks[side];
        if(nextDist<1.e30 && side%2!=second%2){
            vec2 w=vec2(widths[side],widths[second]);
            float delta=(nextDist-nearest)*w.x*w.y/length(w);
            float weight=floor(min(1.,.5+delta)*255.+.5)/255.;
            ink=mix(inks[second],ink,weight);
        }
    }
    vec2 size=box.zw-box.xy;
    vec2 v=(axis.zw-axis.xy)*size;
    float t=clamp(dot(pixel-box.xy-axis.xy*size,v)/max(dot(v,v),1.e-20),0.,1.);
    vec4 fill=mode.w>0.?vec4(0.):mix(c0,c1,t)*coverage;
    float insideCoverage=clamp(.5-d-mode.z,0.,1.);
    if(any(greaterThan(data,vec4(0.)))) {
        vec4 innerBox=vec4(box.xy+data.xy,box.zw-data.zw);
        vec4 corners=max(vec4(0.),radii-max(data.xzzx,data.yyww));
        insideCoverage=any(greaterThanEqual(innerBox.xy,innerBox.zw)) ? 0. :
            clamp(.5-max(d,distanceToEdges(pixel,innerBox,corners)),0.,1.);
    }
    vec4 edge=ink*(coverage-insideCoverage);
    color=(edge+fill*(1.-edge.a))*opacity;
}
