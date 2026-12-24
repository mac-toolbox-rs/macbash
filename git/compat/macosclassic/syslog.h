/* Mac OS 9 has no system log: only git daemon would write to it. */
#define LOG_ERR 3
#define LOG_WARNING 4
#define LOG_INFO 6
#define LOG_PID 1
#define LOG_DAEMON 24
#define openlog(name, options, facility) ((void)0)
#define syslog(...) ((void)0)
