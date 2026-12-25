#include <stdbool.h>
#include <stdint.h>

typedef struct { uint32_t status, from, to; float level; } Look;

int it_start(const char *voice, bool silent, char *(*native)(const char *), void (*changed)(void));
char *it_command(const char *request);
char *it_state(void);
void it_free(char *text);
Look it_look(void);
uint64_t it_begin(void);
bool it_is_current(uint64_t request);
void it_prepare(const char *text);
int it_command_line(void);
const char *it_folder(void);
