// Live delay test: a picture with the clock in it, a beep and a flash every second, sent to a local RTMP server
#include <obs.h>
#include <obs-nix-platform.h>
#include <util/platform.h>
#include <util/threading.h>
#include <X11/Xlib.h>
#include <X11/Xlib-xcb.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
static uint64_t t0; static volatile bool stop_audio; static FILE *plog;
struct src { obs_source_t *s; pthread_t th; };
static void *aud(void *d){ struct src*x=d; uint64_t n=0; uint64_t base=os_gettime_ns(); float b[480];
 while(!stop_audio){ uint64_t ts=base+n*10000000ULL; os_sleepto_ns(ts);
  for(int i=0;i<480;i++){ uint64_t ms=(ts+i*1000000000ULL/48000-t0)/1000000ULL; double s=(double)(n*480+i)/48000; b[i]=(ms%1000<100)?0.5f*sinf(2*M_PI*1000*s):0; }
  struct obs_source_audio a={.data={(uint8_t*)b},.frames=480,.speakers=SPEAKERS_MONO,.format=AUDIO_FORMAT_FLOAT,.samples_per_sec=48000,.timestamp=ts};
  obs_source_output_audio(x->s,&a); n++; } return NULL; }
static const char*nm(void*u){return "t";}
static void*cr(obs_data_t*s,obs_source_t*o){struct src*x=bzalloc(sizeof*x);x->s=o;pthread_create(&x->th,NULL,aud,x);return x;}
static void de(void*d){struct src*x=d;stop_audio=true;pthread_join(x->th,NULL);bfree(x);}
static uint32_t W(void*d){return 640;} static uint32_t H(void*d){return 360;}
static void rect(float x,float y,float w,float h,bool on){ gs_effect_t*e=obs_get_base_effect(OBS_EFFECT_SOLID); struct vec4 c; float v=on?1:0; vec4_set(&c,v,v,v,1);
 gs_effect_set_vec4(gs_effect_get_param_by_name(e,"color"),&c); while(gs_effect_loop(e,"Solid")){ gs_matrix_push(); gs_matrix_translate3f(x,y,0); gs_draw_sprite(NULL,0,w,h); gs_matrix_pop(); } }
static void re(void*d,gs_effect_t*e){ uint64_t ms=(obs_get_video_frame_time()-t0)/1000000ULL; rect(0,0,640,180,ms%1000<100); for(int i=0;i<20;i++) rect(i*32,180,32,180,(ms>>i)&1); }
static struct obs_source_info si={.id="t",.type=OBS_SOURCE_TYPE_INPUT,.output_flags=OBS_SOURCE_VIDEO|OBS_SOURCE_CUSTOM_DRAW|OBS_SOURCE_AUDIO,.get_name=nm,.create=cr,.destroy=de,.get_width=W,.get_height=H,.video_render=re};
static void pk(obs_output_t*o,struct encoder_packet*p,struct encoder_packet_time*t,void*u){ fprintf(plog,"%c %.3f %.3f %d\n",p->type==OBS_ENCODER_VIDEO?'v':'a',(os_gettime_ns()-t0)/1e9,(double)p->dts/p->timebase_den,(int)p->keyframe); }
static volatile bool stopped; static void st(void*d,calldata_t*c){ printf("%.2f SIGNAL stop code %lld\n",(os_gettime_ns()-t0)/1e9,calldata_int(c,"code")); stopped=true; }
static void lg(int l,const char*f,va_list a,void*p){ if(l<=LOG_INFO){ char b[4096]; vsnprintf(b,4096,f,a); if(strstr(b,"elay")||strstr(b,"kipped")||l<=LOG_WARNING) printf("   [%6.2f] %s\n",t0?(os_gettime_ns()-t0)/1e9:0,b);} }
int main(int c,char**v){ // url startdelay seconds bframes encoder fps_num fps_den [t:delay:rest ...] ; delay -1 = stop
 setvbuf(stdout,NULL,_IOLBF,0); base_set_log_handler(lg,NULL); plog=fopen(getenv("PLOG")?getenv("PLOG"):"pk.txt","w");
 obs_set_nix_platform(OBS_NIX_PLATFORM_X11_EGL); obs_set_nix_platform_display(XOpenDisplay(NULL));
 if(!obs_startup("en-US",NULL,NULL)) return 1; const char*R=getenv("R"); char p[512]; snprintf(p,512,"%s/share/obs/libobs/",R); obs_add_data_path(p);
 int fn=atoi(v[6]),fd=atoi(v[7]);
 struct obs_video_info ovi={.graphics_module="libobs-opengl",.fps_num=fn,.fps_den=fd,.base_width=640,.base_height=360,.output_width=640,.output_height=360,.output_format=VIDEO_FORMAT_NV12,.gpu_conversion=true,.colorspace=VIDEO_CS_709,.range=VIDEO_RANGE_PARTIAL,.scale_type=OBS_SCALE_BILINEAR};
 int r=obs_reset_video(&ovi); if(r){printf("video %d\n",r);return 1;} struct obs_audio_info oai={48000,SPEAKERS_STEREO}; obs_reset_audio(&oai);
 char b[512],da[512]; snprintf(b,512,"%s/lib/obs-modules/core",R); snprintf(da,512,"%s/share/obs/obs-modules/core/%%module%%",R);
 const char*mods[]={"rtmp-services","obs-x264","obs-outputs","obs-ffmpeg"}; for(int i=0;i<4;i++){ obs_module_t*m; char q[600],dd[600]; snprintf(q,600,"%s/%s.so",b,mods[i]); snprintf(dd,600,"%s/share/obs/obs-modules/core/%s",R,mods[i]); if(obs_open_module(&m,q,dd)==0) obs_init_module(m); else printf("module %s failed\n",mods[i]); }
 obs_register_source(&si); obs_post_load_modules(); t0=os_gettime_ns(); obs_source_t*s=obs_source_create("t","t",NULL,NULL); obs_set_output_source(0,s);
 obs_data_t*es=obs_data_create(); obs_data_set_int(es,"bitrate",1500); obs_data_set_string(es,"rate_control","CBR"); obs_data_set_int(es,"keyint_sec",atoi(getenv("KEY")?getenv("KEY"):"2")); obs_data_set_int(es,"bf",atoi(v[4])); obs_data_set_string(es,"preset","veryfast"); obs_data_set_string(es,"profile","high"); 
 obs_encoder_t*ve=obs_video_encoder_create(v[5],"v",es,NULL); obs_encoder_set_video(ve,obs_get_video()); obs_encoder_t*ae=obs_audio_encoder_create("ffmpeg_aac","a",NULL,0,NULL); obs_encoder_set_audio(ae,obs_get_audio());
 obs_data_t*ss=obs_data_create(); obs_data_set_string(ss,"server",v[1]); obs_data_set_string(ss,"key","k"); obs_service_t*sv=obs_service_create("rtmp_custom","s",ss,NULL);
 obs_output_t*o=obs_output_create("rtmp_output","stream",NULL,NULL); obs_output_set_video_encoder(o,ve); obs_output_set_audio_encoder(o,ae,0); obs_output_set_service(o,sv); obs_output_set_reconnect_settings(o,getenv("RECON")?20:0,1);
 signal_handler_connect(obs_output_get_signal_handler(o),"stop",st,NULL); obs_output_add_packet_callback(o,pk,NULL);
 if(!getenv("NOCARD")){ int w=1280,h=720; uint8_t*im=malloc(w*h*4); for(int i=0;i<w*h;i++){im[i*4]=40;im[i*4+1]=120;im[i*4+2]=255;im[i*4+3]=255;} obs_set_delay_card(false,im,w,h); free(im);}
 obs_output_t*o2=NULL; obs_service_t*sv2=NULL; if(getenv("TWO")){ obs_data_t*q=obs_data_create(); obs_data_set_string(q,"server",getenv("TWO")); obs_data_set_string(q,"key","k"); sv2=obs_service_create("rtmp_custom","s2",q,NULL); obs_data_release(q); o2=obs_output_create("rtmp_output","stream2",NULL,NULL); obs_output_set_video_encoder(o2,ve); obs_output_set_audio_encoder(o2,ae,0); obs_output_set_service(o2,sv2); obs_output_set_delay(o2,atoi(v[2]),0); printf("second %d\n",obs_output_start(o2)); }
 obs_output_set_delay(o,atoi(v[2]),0); printf("start %d %s\n",obs_output_start(o),obs_output_get_last_error(o)?obs_output_get_last_error(o):""); double len=atof(v[3]); int k=8; double nextp=0;
 while(!stopped){ double n=(os_gettime_ns()-t0)/1e9; if(n>len+60){printf("TIMEOUT\n");break;} if(n>len&&len>0){ printf("%.2f stop\n",n); obs_output_stop(o); if(o2)obs_output_stop(o2); len=-1;} if(len<0&&0)break;
  if(k<c){ double at;int dl,rs=0; sscanf(v[k],"%lf:%d:%d",&at,&dl,&rs); if(n>=at){ if(dl==-2){printf("%.2f start again %d\n",n,obs_output_start(o));} else if(dl==-1){printf("%.2f stop\n",n);obs_output_stop(o);} else if(o2)obs_output_set_live_delay(o2,dl,rs); printf("%.2f set delay %d%s -> %d\n",n,dl,rs?" (rest first)":"",obs_output_set_live_delay(o,dl,rs)); k++; } }
  if(n>=nextp){ nextp=n+1; struct obs_live_delay_info i; uint32_t ms=0; bool lv=obs_live_delay_now(&ms,NULL); if(obs_output_get_live_delay(o,&i)) printf("%.1f state %d cur %.1f target %.1f left %.1f card %d %llu kB  source: %d %u\n",n,i.state,i.current_ms/1e3,i.target_ms/1e3,i.left_ms/1e3,i.card,(unsigned long long)i.bytes/1000,lv,ms); }
  os_sleep_ms(20); }
 os_sleep_ms(o2?2500:500); if(o2){obs_output_release(o2);obs_service_release(sv2);} obs_output_release(o); obs_service_release(sv); obs_encoder_release(ve); obs_encoder_release(ae); obs_set_output_source(0,NULL); obs_source_release(s); obs_data_release(es); obs_data_release(ss); obs_shutdown(); obs_set_delay_card(false,NULL,0,0); printf("leaks %ld\n",bnum_allocs()); return 0; }
