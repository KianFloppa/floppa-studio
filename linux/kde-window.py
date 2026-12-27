#!/usr/bin/env python3
"""A pretend window for kde-test.sh: name for the desktop, title, width, height, seconds, "full" for fullscreen."""
import sys
from PyQt6.QtCore import QTimer
from PyQt6.QtWidgets import QApplication, QLabel

app = QApplication(sys.argv[:1])
app.setDesktopFileName(sys.argv[1])
w = QLabel(sys.argv[2])
w.setWindowTitle(sys.argv[2])
w.resize(int(sys.argv[3]), int(sys.argv[4]))
w.showFullScreen() if sys.argv[6:] == ["full"] else w.show()
QTimer.singleShot(int(sys.argv[5]) * 1000, app.quit)
app.exec()
