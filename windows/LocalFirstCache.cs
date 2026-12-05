using System.IO;
using System.Runtime.InteropServices;

namespace Nightwell.Native;

// Windows provides winsqlite3.dll on supported Windows 10/11 versions.
// Only encrypted, rebuildable snapshots are stored here. On unsupported
// systems the caller keeps the existing protected-file fallback.
internal static class LocalFirstCache
{
    const string Library = "winsqlite3.dll";
    const int Ok = 0, Row = 100, Done = 101;
    static readonly IntPtr Transient = new(-1);
    static readonly object Gate = new();
    static string DatabasePath => Path.Combine(NativeAPI.Storage, "library.sqlite");
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    static extern int sqlite3_open_v2([MarshalAs(UnmanagedType.LPUTF8Str)] string path, out IntPtr db, int flags, IntPtr vfs);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    static extern int sqlite3_close(IntPtr db);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    static extern int sqlite3_busy_timeout(IntPtr db, int ms);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    static extern int sqlite3_exec(IntPtr db, [MarshalAs(UnmanagedType.LPUTF8Str)] string sql, IntPtr callback, IntPtr context, IntPtr error);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    static extern int sqlite3_prepare_v2(IntPtr db, [MarshalAs(UnmanagedType.LPUTF8Str)] string sql, int length, out IntPtr stmt, IntPtr tail);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    static extern int sqlite3_finalize(IntPtr stmt);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    static extern int sqlite3_bind_text(IntPtr stmt, int index, [MarshalAs(UnmanagedType.LPUTF8Str)] string value, int length, IntPtr destructor);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    static extern int sqlite3_bind_blob(IntPtr stmt, int index, byte[] value, int length, IntPtr destructor);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    static extern int sqlite3_bind_int64(IntPtr stmt, int index, long value);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    static extern int sqlite3_step(IntPtr stmt);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    static extern int sqlite3_column_bytes(IntPtr stmt, int col);
    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    static extern IntPtr sqlite3_column_blob(IntPtr stmt, int col);
    static T WithDatabase<T>(Func<IntPtr,T> action, T fallback)
    {
        lock(Gate){
            IntPtr db=IntPtr.Zero;
            try{
                Directory.CreateDirectory(NativeAPI.Storage);
                if(sqlite3_open_v2(DatabasePath,out db,2|4|65536,IntPtr.Zero)!=Ok)return fallback;
                sqlite3_busy_timeout(db,1500);
                if(sqlite3_exec(db,"CREATE TABLE IF NOT EXISTS snapshots (scope TEXT PRIMARY KEY NOT NULL,payload BLOB NOT NULL,updated INTEGER NOT NULL)",IntPtr.Zero,IntPtr.Zero,IntPtr.Zero)!=Ok)return fallback;
                return action(db);
            }catch{return fallback;}
            finally{if(db!=IntPtr.Zero)try{sqlite3_close(db);}catch{}}
        }
    }
    public static byte[]? Read(string key)=>WithDatabase<byte[]?>(db=>{
        IntPtr stmt=IntPtr.Zero;
        try{
            if(sqlite3_prepare_v2(db,"SELECT payload FROM snapshots WHERE scope=?",-1,out stmt,IntPtr.Zero)!=Ok||
               sqlite3_bind_text(stmt,1,key,-1,Transient)!=Ok||sqlite3_step(stmt)!=Row)return null;
            int length=sqlite3_column_bytes(stmt,0);
            IntPtr bytes=sqlite3_column_blob(stmt,0);
            if(length<=0||length>16*1024*1024||bytes==IntPtr.Zero)return null;
            byte[] data=new byte[length];Marshal.Copy(bytes,data,0,length);return data;
        }finally{if(stmt!=IntPtr.Zero)sqlite3_finalize(stmt);}
    },null);
    public static bool Write(string key,byte[] encrypted){
        if(encrypted.Length==0||encrypted.Length>16*1024*1024)return false;
        return WithDatabase(db=>{
            IntPtr stmt=IntPtr.Zero;
            try{
                if(sqlite3_prepare_v2(db,"INSERT OR REPLACE INTO snapshots(scope,payload,updated) VALUES(?,?,?)",-1,out stmt,IntPtr.Zero)!=Ok||
                   sqlite3_bind_text(stmt,1,key,-1,Transient)!=Ok||
                   sqlite3_bind_blob(stmt,2,encrypted,encrypted.Length,Transient)!=Ok||
                   sqlite3_bind_int64(stmt,3,DateTimeOffset.UtcNow.ToUnixTimeMilliseconds())!=Ok||
                   sqlite3_step(stmt)!=Done)return false;
            }finally{if(stmt!=IntPtr.Zero)sqlite3_finalize(stmt);}
            sqlite3_exec(db,"DELETE FROM snapshots WHERE scope NOT IN (SELECT scope FROM snapshots ORDER BY updated DESC LIMIT 16)",IntPtr.Zero,IntPtr.Zero,IntPtr.Zero);
            return true;
        },false);
    }
}
