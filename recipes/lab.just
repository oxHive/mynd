# Local lab: fresh mynd devices, sqld and Wardn in containers (README, "Local lab").

# Wipe the lab, then build and start a fresh one. WARDN_VERSION=v0.1.0 or WARDN_DIR=path picks the wardn
lab-up:
  lab/lab.sh up

# Rebuild mynd and restart the devices, keeping their data
lab-restart:
  lab/lab.sh restart

# Check that hive and org sync work and pi is empty. Stores two memories on laptop
lab-check:
  lab/lab.sh check

# Remove the lab's containers, data and network
lab-down:
  lab/lab.sh down
