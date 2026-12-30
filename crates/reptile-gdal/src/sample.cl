#pragma OPENCL EXTENSION cl_khr_fp64 : enable
#pragma OPENCL FP_CONTRACT OFF
kernel void resample(global const uchar* src,global uchar4* dst,int2 size,double4 step){
 int x=get_global_id(0),y=get_global_id(1);
 int index=y*get_global_size(0)+x;
 double2 p=step.xy+(double2)(x,y)*step.zw;
 if(any(p<0.0)||any(p>=convert_double2(size))){dst[index]=(uchar4)(0);return;}
 p=clamp(p-0.5,(double2)(0),convert_double2(size-1));
 int2 a=convert_int2(p),b=min(a+1,size-1);
 double2 f=p-convert_double2(a);
 uchar4 color=(uchar4)(255);
 for(int c=0;c<3;c++){
  int i=c*size.x*size.y;
  double top=src[i+a.y*size.x+a.x]*(1-f.x)+src[i+a.y*size.x+b.x]*f.x;
  double bottom=src[i+b.y*size.x+a.x]*(1-f.x)+src[i+b.y*size.x+b.x]*f.x;
  color[c]=convert_uchar_sat_rtz(top*(1-f.y)+bottom*f.y);
 }
 dst[index]=color;
}