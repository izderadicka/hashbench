# Comparing performance on new modern hash algorithms

This tool should compare hashing performace of hash algorithms:
- SHA256
- SHA512
- SHA3-256
- SHA3-512
- BLAKE3

It should test on small size data 1k, 16k, medium size 1M, 10M and large size - 100M and 1G

Use proven and performant rust crates. 

Final output is comparison table with bytes / second throughput for algorithm and sizes.

Results should have some statistical significance - so measurements should be done many times and calculate usual values - mean, standard deviation etc.

For nativelly parallel algoritms use 8 core,  but do not invent any non-standard optimalizations.

Also do not try to invent any special optimalization - I'm interested in performace in normal use case scenarios.

Generate data in memory - to enable maximum throughput, say 100M  for 1G+, just repeat data (or if better approach)

Keep it simple stupid.