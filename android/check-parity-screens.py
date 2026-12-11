"""Capture and assert app-owned screen hierarchies at phone and compact sizes."""
import os, pathlib, subprocess, time, re, xml.etree.ElementTree as ET
OUT=pathlib.Path("android/screenshots")
OUT.mkdir(parents=True,exist_ok=True)
(OUT/"source-commit.txt").write_text(subprocess.check_output(["git","rev-parse","HEAD"],text=True),encoding="utf-8")
APP="fun.nightwell.music"
def adb(*args, binary=False):
    return subprocess.check_output(["adb",*args],timeout=45,text=not binary)
SCREENS={
 "Главная": ["Твой ритм"],
 "home-coach-1": ["Новая подборка","Зажми кнопку воспроизведения","Далее"],
 "home-coach-2": ["Настройки подборки","Свайпни вверх по главной","Понятно"],
 "home-coach-3": ["Больше не показывать?","Показывать снова"],
 "Поиск": ["Поиск"],
 "Медиатека": ["Избранное","Ещё в медиатеке"],
 "Избранное": ["Избранное"],
 "Плейлисты": ["Плейлисты"],
 "playlist-tracks": ["Мой плейлист 1","Воспроизвести","Nightwell Music · Исполнитель"],
 "player": ["СЕЙЧАС ИГРАЕТ","Звук трека","Текст песни","Прошедшее время","Оставшееся время"],
 "player-lyrics": ["Найти строку","Текст песни","Звук трека","Прошедшее время","Оставшееся время"],
 "queue": ["Очередь"],
 "settings": ["Настройки","Темы","Кастомизация"],
 "settings-playback": ["Воспроизведение","Эквалайзер"],
 "history": ["История","Недавнее","7 дней","30 дней","Трек или исполнитель","Недавние прослушивания"],
 "identity": ["Music Identity","Твоя музыка"],
 "settings-customization": ["Кастомизация","Свайп вверх в плеере","Объёмная очередь"],
 "wave-settings": ["Настроить подборку","Новогодняя подборка"],
 "identity-stories": ["Music Identity Stories","Время с музыкой"],
 "themes": ["Темы","Стандартная","Vice Nights"],
 "child-mode": ["Детский режим","Изменить настройки"],
 "auth": ["Вход","Войти"],
}
positions={}
def capture(screen,suffix,expected):
    adb("shell","am","force-stop",APP)
    adb("shell","am","start","-W","-n",APP+"/.MainActivity","--ez","nativeSmoke","true","--es","screen",screen)
    last=""
    for attempt in range(6):
        try:
            time.sleep(1.5)
            adb("shell","uiautomator","dump","/sdcard/nightwell-window.xml")
            xml=adb("shell","cat","/sdcard/nightwell-window.xml")
            nodes=list(ET.fromstring(xml).iter("node"))
            assert any(n.get("package")==APP for n in nodes),"app not visible"
            values=" ".join((n.get("text","")+" "+n.get("content-desc","")) for n in nodes)
            assert "isn't responding" not in values and "keeps stopping" not in values,"app crashed"
            assert all(value.casefold() in values.casefold() for value in expected),(screen,expected,values[:1200])
            if screen in ("Главная","Поиск","Медиатека","Избранное","Плейлисты","playlist-tracks"):
                assert not any(n.get("text")=="⌕" for n in nodes),"obsolete top search button"
            if screen=="settings-playback":
                assert "Быстрый (1 с)" not in values,"obsolete buffer label"
                assert "Авто" in values,"automatic buffer setting missing"
            if screen=="history":
                labels={}
                for name in ("Недавнее","7 дней","30 дней"):
                    node=next((n for n in nodes if n.get("text")==name),None)
                    assert node is not None,("missing history segment",name)
                    labels[name]=list(map(int,re.findall(r"\d+",node.get("bounds",""))))
                density=420/160 if suffix=="1080" else 320/160
                for left,right in zip(("Недавнее","7 дней"),("7 дней","30 дней")):
                    assert labels[right][0]-labels[left][2]>=6*density,("history segments too close",labels)
            if screen=="Поиск":
                field=next((n for n in nodes if n.get("class","").endswith("EditText")),None)
                assert field is not None,"search field missing"
                bounds=list(map(int,re.findall(r"\d+",field.get("bounds",""))))
                assert len(bounds)==4 and 35 <= (bounds[3]-bounds[1])/(420/160 if suffix=="1080" else 320/160) <= 64,("search field height",bounds)
            if screen in ("player","player-lyrics"):
                for prefix in ("Перемешивание","Предыдущий трек","Следующий трек","Повтор"):
                    hits=[n for n in nodes if n.get("content-desc","").startswith(prefix) and n.get("clickable")=="true" and n.get("enabled")=="true"]
                    if prefix=="Перемешивание" and not hits:
                        hits=[n for n in nodes if "перемешивание" in n.get("content-desc","").lower() and n.get("clickable")=="true" and n.get("enabled")=="true"]
                    assert hits,("missing clickable transport control",prefix)
            if screen in ("player","player-lyrics") and suffix!="landscape":
                controls={}
                for label in ("Прошедшее время","Оставшееся время","Звук трека","Текст песни"):
                    node=next((n for n in nodes if n.get("content-desc")==label),None)
                    assert node is not None,("missing player control",label)
                    b=list(map(int,re.findall(r"\d+",node.get("bounds",""))))
                    assert len(b)==4 and b[3]>b[1] and b[2]>b[0],("invalid bounds",label,b)
                    controls[label]=(b[1],b[3])
                density=420/160 if suffix=="1080" else 320/160
                screen_height=2400 if suffix=="1080" else 1280
                assert controls["Звук трека"][1]-controls["Звук трека"][0]>=36*density,("clipped quick controls",controls)
                assert controls["Звук трека"][1]<=screen_height,("controls outside screen",controls)
                if screen=="player":positions[suffix]=controls
                elif suffix in positions:
                    for label in controls:
                        assert abs(positions[suffix][label][0]-controls[label][0])<=2*density,("controls shifted in lyrics",label,positions[suffix][label],controls[label])
            (OUT/(screen+"-"+suffix+".xml")).write_text(xml,encoding="utf-8")
            (OUT/(screen+"-"+suffix+".png")).write_bytes(adb("exec-out","screencap","-p",binary=True))
            print("Verified",screen,suffix,flush=True)
            return
        except (AssertionError,ET.ParseError,subprocess.SubprocessError) as error:last=str(error)
    (OUT/(screen+"-"+suffix+"-FAILED.txt")).write_text(last,encoding="utf-8")
    try:
        (OUT/(screen+"-"+suffix+"-FAILED.png")).write_bytes(adb("exec-out","screencap","-p",binary=True))
        (OUT/(screen+"-"+suffix+"-logcat.txt")).write_text(adb("logcat","-d","-t","400"),encoding="utf-8")
    except subprocess.SubprocessError as diagnostics:
        (OUT/(screen+"-"+suffix+"-diagnostics-unavailable.txt")).write_text(str(diagnostics),encoding="utf-8")
    raise RuntimeError(last)
errors=[]
def checked(screen,suffix,expected):
    try:capture(screen,suffix,expected)
    except Exception as error:errors.append(f"{screen}-{suffix}: {error}");print(errors[-1],flush=True)
profile=os.environ.get("NW_SCREEN_PROFILE","all")
if profile not in ("all","1080","720","landscape"):
    raise ValueError("Invalid NW_SCREEN_PROFILE")
try:
    if profile in ("all","1080"):
        adb("shell","wm","size","1080x2400");adb("shell","wm","density","420")
        for screen,expected in SCREENS.items():checked(screen,"1080",expected)
    if profile in ("all","720"):
        adb("shell","wm","size","720x1280");adb("shell","wm","density","320")
        for screen in ["Главная","Поиск","home-coach-1","home-coach-2","home-coach-3","playlist-tracks","player","player-lyrics","settings","history","identity","settings-customization","wave-settings","themes"]:checked(screen,"720",SCREENS[screen])
    if profile in ("all","landscape"):
        adb("shell","wm","size","1080x2400");adb("shell","wm","density","420")
        adb("shell","settings","put","system","accelerometer_rotation","0")
        adb("shell","settings","put","system","user_rotation","1")
        checked("player","landscape",SCREENS["player"])
except Exception as failure:
    errors.append(f"{profile}: emulator infrastructure failure: {failure}")
finally:
    try:
        adb("shell","wm","size","reset");adb("shell","wm","density","reset");adb("shell","settings","put","system","user_rotation","0")
    except subprocess.SubprocessError as failure:
        errors.append(f"{profile}: emulator cleanup unavailable: {failure}")
    (OUT/"validation-results.txt").write_text("\n".join(errors) if errors else "All screen checks passed.\n",encoding="utf-8")
if errors:raise RuntimeError("\n".join(errors))
