"""Wildledger: your Arena collection, on your own computer."""
import os
import sys

if os.environ.get("SUDO_UID"):
    sys.dont_write_bytecode = True  # the commands also pass -B, which covers this file

APP_NAME = "Wildledger"
__version__ = "0.1.0"
