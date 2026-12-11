"""Install the playlist rename API into the deployed Nightwell server.

Usage: python install_playlist_management.py --target /path/to/server
Backs up app.py, preserves the playlist ID and all playlist data.
Restart the server after installation.
"""
import argparse
import ast
import datetime
import os
from pathlib import Path
import shutil
import tempfile

ROUTE = '''@app.patch('/api/playlists/{pid}')
async def rename_playlist(pid: str, request: Request):
    s = session(request)
    body = await payload(request)
    name = body.get('name') if isinstance(body, dict) else None
    if not isinstance(name, str) or not 1 <= len(name.strip()) <= 80:
        fail(400, 'Название должно содержать от 1 до 80 символов')
    name = name.strip()
    with core.db() as c:
        own(c, s, pid)
        c.execute('UPDATE playlists SET name=? WHERE id=? AND user_id=?',
                  (name, pid, s['user_id']))
    return {'id': pid, 'name': name}

'''

def patch(source):
    tree = ast.parse(source)
    for node in tree.body:
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            for decorator in node.decorator_list:
                if isinstance(decorator, ast.Call) and decorator.args:
                    path = decorator.args[0]
                    if isinstance(path, ast.Constant) and path.value == '/api/playlists/{pid}':
                        method = getattr(decorator.func, 'attr', '')
                        if method in ('patch', 'put') or method == 'api_route':
                            raise ValueError('Маршрут изменения плейлиста уже существует. Проверьте его вручную.')
    marker = "@app.delete('/api/playlists/{pid}')"
    if source.count(marker) != 1:
        raise ValueError('Не найден однозначный маршрут удаления плейлиста. app.py не изменён.')
    changed = source.replace(marker, ROUTE + marker, 1)
    compile(changed, 'app.py', 'exec')
    return changed

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--target', default='.')
    args = parser.parse_args()
    file = Path(args.target).resolve() / 'app.py'
    raw = file.read_bytes()
    source = raw.decode('utf-8-sig')
    if ROUTE.strip() in source:
        print('Обновление уже установлено.')
        return
    changed = patch(source)
    backup = file.parent / 'backups' / ('playlist-management-' + datetime.datetime.now().strftime('%Y%m%d-%H%M%S-%f'))
    backup.mkdir(parents=True)
    shutil.copy2(file, backup / file.name)
    fd, temp = tempfile.mkstemp(prefix='app-playlist-', suffix='.tmp', dir=file.parent)
    try:
        with os.fdopen(fd, 'w', encoding='utf-8', newline='') as stream:
            stream.write(changed)
        shutil.copymode(file, temp)
        os.replace(temp, file)
    finally:
        if os.path.exists(temp):
            os.unlink(temp)
    print('Готово. Резервная копия:', backup)
    print('Перезапустите сервер. ID и состав плейлистов не изменены.')

if __name__ == '__main__':
    main()
