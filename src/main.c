#define _GNU_SOURCE
#include "metrics.h"
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/random.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <unistd.h>

#define MAX_REQUEST 8192
#define MAX_FILE 131072
static volatile sig_atomic_t running = 1;
static void stop(int signum) { (void)signum; running = 0; }
static void help(const char *program) {
    fprintf(stderr,"POP — PC Over Phone (read-only prototype)\n"
        "Usage: %s [--bind IPv4] [--port 8733] [--web DIR] [--token HEX64]\n"
        "Default: 127.0.0.1:8733. Use --bind 0.0.0.0 for trusted LAN.\n",program);
}
static void sendall(int fd, const void *data, size_t length) {
    const char *p = data;
    while (length) {
        ssize_t sent = send(fd, p, length, MSG_NOSIGNAL);
        if (sent <= 0) { if (sent < 0 && errno == EINTR) continue; return; }
        p += sent; length -= (size_t)sent;
    }
}
static void answer(int fd, int status, const char *mime, const void *body, size_t n) {
    char head[1200];
    const char *reason=status==200?"OK":status==401?"Unauthorized":status==404?"Not Found":status==405?"Method Not Allowed":status==413?"Payload Too Large":"Bad Request";
    int count = snprintf(head,sizeof head,
      "HTTP/1.1 %d %s\r\nContent-Type: %s\r\nContent-Length: %zu\r\n"
      "Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n"
      "X-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\n"
      "Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'\r\n"
      "Connection: close\r\n\r\n",status,reason,mime,n);
    if (count<0 || count>=(int)sizeof head) return;
    sendall(fd,head,(size_t)count);
    if(body && n) sendall(fd,body,n);
}
static void simple(int fd,int status,const char *message) {
    answer(fd,status,"text/plain; charset=utf-8",message,strlen(message));
}
static int verify_token(const char *headers,const char *expected) {
    const char *p=headers;
    const char *needle="x-pop-token:";
    while (*p) {
        const char *end=strstr(p,"\r\n");
        if (!end || end==p) break;
        if ((size_t)(end-p)>strlen(needle) && strncasecmp(p,needle,strlen(needle))==0) {
            p+=strlen(needle);
            while (*p==' '||*p=='\t') p++;
            size_t n=(size_t)(end-p);
            if (n!=64) return 0;
            unsigned diff=0;
            for (size_t i=0;i<64;i++) diff|=(unsigned char)p[i]^(unsigned char)expected[i];
            return diff==0;
        }
        p=end+2;
    }
    return 0;
}
static void serve_file(int fd,const char *dir,const char *name,const char *mime) {
    char path[1024];
    if(snprintf(path,sizeof path,"%s/%s",dir,name)>=(int)sizeof path) { simple(fd,404,"Not found\n"); return; }
    int f=open(path,O_RDONLY|O_CLOEXEC|O_NOFOLLOW);
    if(f<0) { simple(fd,404,"Not found\n"); return; }
    struct stat st;
    if(fstat(f,&st)!=0 || !S_ISREG(st.st_mode) || st.st_size<0 || st.st_size>MAX_FILE){close(f);simple(fd,404,"Not found\n");return;}
    char *data=malloc((size_t)st.st_size+1);
    if(!data){close(f);simple(fd,400,"Memory unavailable\n");return;}
    size_t used=0;
    while(used<(size_t)st.st_size){ssize_t n=read(f,data+used,(size_t)st.st_size-used);if(n<=0)break;used+=(size_t)n;}
    close(f);
    answer(fd,200,mime,data,used);
    free(data);
}
static void handle(int fd,const char *web,const char *token,PopMetrics *m) {
    struct timeval timeout={.tv_sec=1,.tv_usec=0};
    setsockopt(fd,SOL_SOCKET,SO_RCVTIMEO,&timeout,sizeof timeout);
    setsockopt(fd,SOL_SOCKET,SO_SNDTIMEO,&timeout,sizeof timeout);
    char req[MAX_REQUEST+1];size_t used=0;
    while(used<MAX_REQUEST){
        ssize_t n=recv(fd,req+used,MAX_REQUEST-used,0);
        if(n<0&&errno==EINTR)continue;
        if(n<=0)break;
        used+=(size_t)n; req[used]=0;
        if(strstr(req,"\r\n\r\n"))break;
    }
    if(used>=MAX_REQUEST){simple(fd,413,"Request too large\n");return;}
    if(used<14 || !strstr(req,"\r\n\r\n")){simple(fd,400,"Invalid HTTP request\n");return;}
    char method[12],path[128],version[16];
    if(sscanf(req,"%11s %127s %15s",method,path,version)!=3 || strcmp(version,"HTTP/1.1")!=0){simple(fd,400,"Invalid HTTP request\n");return;}
    if(strcmp(method,"GET")!=0){simple(fd,405,"POP is read-only; no remote commands in v0.1\n");return;}
    if(!strcmp(path,"/") || !strcmp(path,"/index.html")){serve_file(fd,web,"index.html","text/html; charset=utf-8");return;}
    if(!strcmp(path,"/app.css")){serve_file(fd,web,"app.css","text/css; charset=utf-8");return;}
    if(!strcmp(path,"/app.js")){serve_file(fd,web,"app.js","application/javascript; charset=utf-8");return;}
    if(!strcmp(path,"/api/metrics")){
        const char *headers=strstr(req,"\r\n");
        if(!headers || !verify_token(headers+2,token)){simple(fd,401,"Missing or invalid token\n");return;}
        char json[2048]; pop_metrics_json(m,json,sizeof json);
        answer(fd,200,"application/json; charset=utf-8",json,strlen(json));return;
    }
    if(!strcmp(path,"/health")){simple(fd,200,"POP ready (read-only)\n");return;}
    simple(fd,404,"Not found\n");
}
int main(int argc,char **argv) {
    const char *bind_ip="127.0.0.1",*web="web",*given_token=NULL;
    int port=8733;
    for(int i=1;i<argc;i++){
        if(!strcmp(argv[i],"--bind")&&i+1<argc)bind_ip=argv[++i];
        else if(!strcmp(argv[i],"--port")&&i+1<argc){char *end;long v=strtol(argv[++i],&end,10);if(*end||v<1024||v>65535){help(argv[0]);return 2;}port=(int)v;}
        else if(!strcmp(argv[i],"--web")&&i+1<argc)web=argv[++i];
        else if(!strcmp(argv[i],"--token")&&i+1<argc)given_token=argv[++i];
        else{help(argv[0]);return 2;}
    }
    char token[65]={0};
    if(given_token){
        if(strlen(given_token)!=64||strspn(given_token,"0123456789abcdefABCDEF")!=64){fprintf(stderr,"Token must be 64 hexadecimal characters.\n");return 2;}
        snprintf(token,sizeof token,"%s",given_token);
    }else{
        unsigned char random_bytes[32];
        if(getrandom(random_bytes,sizeof random_bytes,0)!=(ssize_t)sizeof random_bytes){perror("getrandom");return 1;}
        for(int j=0;j<32;j++)sprintf(token+j*2,"%02x",random_bytes[j]);
    }
    struct in_addr ip;
    if(inet_pton(AF_INET,bind_ip,&ip)!=1){fprintf(stderr,"Invalid IPv4 bind address.\n");return 2;}
    int listener=socket(AF_INET,SOCK_STREAM|SOCK_CLOEXEC,0);
    if(listener<0){perror("socket");return 1;}
    int reuse=1;setsockopt(listener,SOL_SOCKET,SO_REUSEADDR,&reuse,sizeof reuse);
    struct sockaddr_in local={.sin_family=AF_INET,.sin_port=htons((uint16_t)port),.sin_addr=ip};
    if(bind(listener,(struct sockaddr *)&local,sizeof local)<0||listen(listener,8)<0){perror("bind/listen");close(listener);return 1;}
    struct sigaction sa={.sa_handler=stop};sigemptyset(&sa.sa_mask);sigaction(SIGINT,&sa,NULL);sigaction(SIGTERM,&sa,NULL);
    signal(SIGPIPE,SIG_IGN);
    PopMetrics metrics; pop_metrics_init(&metrics);
    fprintf(stdout,"POP v0.1 — read-only / no background polling\n"
      "Listening: http://%s:%d/\n"
      "Token: %s\n"
      "On your phone open http://LAPTOP_LAN_IP:%d/#%s\n"
      "The #token stays inside the browser and is not sent in the URL request.\n"
      "WARNING: HTTP is unencrypted. Trusted isolated LAN only; remote actions are disabled.\n",
      bind_ip,port,token,port,token);
    fflush(stdout);
    while(running){
        int client=accept4(listener,NULL,NULL,SOCK_CLOEXEC);
        if(client<0){if(errno==EINTR)continue;perror("accept");break;}
        handle(client,web,token,&metrics);
        close(client);
    }
    close(listener);
    memset(token,0,sizeof token);
    return 0;
}
