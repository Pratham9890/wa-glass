"""For test.ps1: says what is in a database of messages, or puts a chat into it."""
import sqlite3, sys
c = sqlite3.connect(sys.argv[1])
if "fill" in sys.argv:
    c.execute("INSERT INTO chats (id, name) VALUES ('1@s.whatsapp.net', 'Maya')")
    c.commit()
else:
    names = [r[0] for r in c.execute("SELECT name FROM chats")]
    print(f"version {c.execute('PRAGMA user_version').fetchone()[0]}, chats: {', '.join(names)}")
c.close()
