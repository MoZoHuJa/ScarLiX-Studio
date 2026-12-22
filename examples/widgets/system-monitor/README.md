# System Monitor (sample widget)

Universal SUDP widget descriptor from guide section 9.2. It declares
intent only: data sources from the allowlisted provider registry
(`cpu.usage`, `memory.used`, both requiring `system.metrics.read`),
a refresh policy, and presentation components bound to those sources.
It contains no code and no command execution; adapters translate it
to a target implementation and report what they cannot represent.
