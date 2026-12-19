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

vec4 normalizedCorners(vec4 edges,vec4 c) {
    vec2 size=edges.zw-edges.xy;
    float x=max(c.x+c.y,c.z+c.w), y=max(c.x+c.w,c.y+c.z);
    float f=1.;
    if(x>size.x && x>0.) f=min(f,size.x/x);
    if(y>size.y && y>0.) f=min(f,size.y/y);
    return c*max(0.,f);
}
float distanceToEdges(vec2 p,vec4 edges,vec4 corners) {
    if(any(notEqual(corners,corners.xxxx))) {
        vec4 c=normalizedCorners(edges,corners);
        vec4 gaps=vec4(p-edges.xy,edges.zw-p);
        float d=-min(min(gaps.x,gaps.y),min(gaps.z,gaps.w));
        vec4 u=c-gaps.xzzx, v=c-gaps.yyww;
        for(int i=0;i<4;i++) {
            if(u[i]>0. && v[i]>0.) d=max(d,length(vec2(u[i],v[i]))-c[i]);
        }
        return d;
    }
    vec2 halfSize = (edges.zw-edges.xy)*.5;
    vec2 q = p-edges.xy-halfSize;
    float r=min(corners.x,min(halfSize.x,halfSize.y));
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
#ifdef RUVIS_TEXTURE
// Mitchell-Netravali kernel (B=C=1/3), evaluated on premultiplied samples.
vec4 weights(float t) {
    vec4 u=vec4(1.-t,1.-t,t,t);
    vec4 nearWeight=(1.+u*(9.+u*(27.-21.*u)))/18.;
    vec4 farWeight=u*u*(7.*u-6.)/18.;
    return vec4(farWeight.x,nearWeight.y,nearWeight.z,farWeight.w);
}
vec4 sampleFrame(vec2 uv) {
    ivec2 size=textureSize(source,0);
    if(all(equal(vec2(size),axis.zw)) && all(equal(floor(axis.xy),axis.xy))){
        vec4 c=texture(source,uv);
        return vec4(floor(c.rgb*c.a*255.+.5)/255.,c.a);
    }
    vec2 p=uv*vec2(size)-.5;
    ivec2 start=ivec2(floor(p))-1;
    vec4 x=weights(fract(p.x)), y=weights(fract(p.y));
    vec4 sum=vec4(0.);
    for(int j=0;j<4;j++) for(int i=0;i<4;i++){
        ivec2 xy=clamp(start+ivec2(i,j),ivec2(0),size-1);
        vec4 v=texelFetch(source,xy,0);
        v.rgb=floor(v.rgb*v.a*255.+.5)/255.;
        sum+=v*(x[i]*y[j]);
    }
    sum=clamp(sum,0.,1.);
    if(mode.z>0.) sum.rgb=min(sum.rgb,vec3(sum.a));
    sum=floor(sum*255.+.5)/255.;
    return sum.a==0.?vec4(0.):sum;
}
#endif
// Path edges use little-endian floats in the existing byte atlas. Fetch
// without filtering so signed coordinates survive on GLES and WebGL2.
highp float componentAt(highp ivec2 pos) {
    highp uvec4 b=uvec4(texelFetch(source,pos,0)*255.+.5);
    return uintBitsToFloat(b.x | (b.y<<8u) | (b.z<<16u) | (b.w<<24u));
}
float pathCoverage() {
    vec2 local=vec2(dot(c1.xyz,vec3(pixel,1.)),dot(axis.xyz,vec3(pixel,1.)));
    if(any(lessThan(local,vec2(0)))||any(greaterThanEqual(local,box.zw-box.xy))) return 0.;
    mat2 basis=mat2(radii.x,border.x,radii.y,border.y);
    vec2 p=basis*(local/mode.z)+vec2(radii.z,border.z);
    vec2 dx=basis*(vec2(c1.x,axis.x)/mode.z);
    vec2 dy=basis*(vec2(c1.y,axis.y)/mode.z);
    vec4 jitter=vec4(-.375,-.125,.125,.375);
    vec4 counts[4];
    for(int j=0;j<4;j++) counts[j]=vec4(0);
    float reach=.375*(abs(dx.y)+abs(dy.y));
    highp int width=int(data.z);
    for(highp int i=0;i<int(data.w);i++){
        highp ivec2 pos=ivec2(data.xy)+ivec2((i*4)%width,(i*4)/width);
        float a=componentAt(pos+ivec2(1,0));
        float b=componentAt(pos+ivec2(3,0));
        if(a==b) {
            if(p.y+reach<componentAt(pos)||p.y-reach>=a)
                i+=int(componentAt(pos+ivec2(2,0)));
            continue;
        }
        if(p.y+reach<min(a,b)||p.y-reach>=max(a,b)) continue;
        float x=componentAt(pos);
        float slope=(componentAt(pos+ivec2(2,0))-x)/(b-a);
        for(int j=0;j<4;j++){
            vec4 sy=p.y+dy.y*jitter[j]+dx.y*jitter;
            vec4 sx=p.x+dy.x*jitter[j]+dx.x*jitter;
            counts[j]+=(step(a,sy)-step(b,sy))*(1.-step(x+(sy-a)*slope,sx));
        }
    }
    float sum=0.;
    for(int j=0;j<4;j++){
        vec4 n=abs(counts[j]);
        sum+=dot(mode.w>0.?mod(n,2.):min(n,1.),vec4(.0625));
    }
    return sum;
}
void main(){
    if(mode.x==8.) {
        color=c0*(mode.y*pathCoverage());
        return;
    }
    float opacity=mode.y;
#ifdef RUVIS_TEXTURE
    if(mode.x==5.) {
        vec3 p=vec3(pixel,1.);
        vec2 pos=vec2(dot(c0.xyz,p),dot(c1.xyz,p));
        vec2 local=pos-border.xy;
        vec2 uv=(local-axis.xy)/axis.zw;
        if(any(lessThan(pos,border.xy))||any(greaterThanEqual(pos,border.xy+border.zw))
            ||any(lessThan(local,floor(axis.xy+.5)))||any(greaterThanEqual(local,floor(axis.xy+axis.zw+.5)))) discard;
        vec4 texel=sampleFrame(uv);
        float mask=radii.x>0.?clamp(.5-distanceToBox(pos),0.,1.):1.;
        color=texel*opacity*mask;
        return;
    }
#endif
    if(mode.x==1. || mode.x==4.) {
        color=texelFetch(source,ivec2(floor(pixel-box.xy+data.xy)),0)*opacity;
        return;
    }
    float d=mode.x==0. && mode.z==0. && all(equal(radii,vec4(0.))) ? -1. : distanceToBox(pixel);
    float coverage=clamp(.5-d,0.,1.);
    if(mode.x==6.) {
        float clip=clamp(.5-distanceToEdges(pixel,c1,axis),0.,1.);
        color=c0*(coverage*clip);
        return;
    }
    if(mode.x==3.) {
        ivec2 xy=ivec2(floor(pixel-data.xy));
        if(viewport.y>0.) xy.y=int(data.z)-1-xy.y;
        float mask=mode.w>0.?coverage:1.;
        if(mode.z>0.) {
            float t=clamp((length(pixel-c0.xy)-c0.z)/(c0.w-c0.z),0.,1.);
            mask=coverage*mix(c1.x,c1.y,t);
        }
        float a=1.-opacity*mask;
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
    if(mode.x==7.) {
        vec4 gradient=t<data.y ? mix(c0,c1,clamp((t-data.x)/(data.y-data.x),0.,1.))
            : mix(c1,border,clamp((t-data.y)/(data.z-data.y),0.,1.));
        color=gradient*(coverage*opacity);
        return;
    }
    vec4 fill=mode.w>0.?vec4(0.):mix(c0,c1,t)*coverage;
    float insideCoverage=clamp(.5-d-mode.z,0.,1.);
    if(any(greaterThan(data,vec4(0.)))) {
        vec4 innerBox=vec4(box.xy+data.xy,box.zw-data.zw);
        vec4 corners=max(vec4(0.),normalizedCorners(box,radii)-max(data.xzzx,data.yyww));
        insideCoverage=any(greaterThanEqual(innerBox.xy,innerBox.zw)) ? 0. :
            clamp(.5-max(d,distanceToEdges(pixel,innerBox,corners)),0.,1.);
    }
    vec4 edge=ink*(coverage-insideCoverage);
    color=(edge+fill*(1.-edge.a))*opacity;
}
