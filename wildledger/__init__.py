"""Wildledger: your Arena collection, on your own computer."""
import os
import sys

if os.environ.get("SUDO_UID"):
    sys.dont_write_bytecode = True  # no root-owned cache files in your folder

APP_NAME = "Wildledger"
__version__ = "0.1.0"
