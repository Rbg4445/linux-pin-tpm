#!/bin/sh
# Runs a command as the unprivileged pintpm user with CPU and memory caps, so
# it is killed before it can disturb other services on the host. Run as root.
exec systemd-run --quiet --wait --pipe --collect \
  --uid=pintpm --gid=pintpm --working-directory=/home/pintpm/linux-pin-tpm \
  -p MemoryMax=1500M -p MemorySwapMax=1G -p CPUQuota=100% -p Nice=15 \
  -p IOSchedulingClass=idle -p OOMScoreAdjust=1000 -p PrivateTmp=yes \
  -E HOME=/home/pintpm -E TSS2_LOG=all+none "$@"
