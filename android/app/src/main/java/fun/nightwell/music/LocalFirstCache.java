package fun.nightwell.music;

import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.sqlite.SQLiteDatabase;
import android.database.sqlite.SQLiteOpenHelper;

/** Account/server scoped, bounded SQLite storage for rebuildable library snapshots. */
final class LocalFirstCache extends SQLiteOpenHelper {
    private static LocalFirstCache instance;
    static synchronized LocalFirstCache get(Context context) {
        if(instance==null)instance=new LocalFirstCache(context.getApplicationContext());
        return instance;
    }
    private LocalFirstCache(Context context) {
        super(context,"nightwell-local-first.db",null,1);
    }
    @Override public void onCreate(SQLiteDatabase db){
        db.execSQL("CREATE TABLE snapshots (scope TEXT PRIMARY KEY NOT NULL, payload TEXT NOT NULL, updated INTEGER NOT NULL)");
    }
    @Override public void onUpgrade(SQLiteDatabase db,int previous,int next){
        // This cache is rebuildable. Preserve the existing schema until a migration is needed.
    }
    synchronized String read(String scope){
        try(Cursor row=getReadableDatabase().query("snapshots",new String[]{"payload"},
                "scope=?",new String[]{scope},null,null,null,"1")){
            return row.moveToFirst()?row.getString(0):null;
        }catch(Exception ignored){return null;}
    }
    synchronized boolean write(String scope,String payload){
        if(payload==null||payload.isEmpty()||payload.length()>2000000)return false;
        try{
            SQLiteDatabase db=getWritableDatabase();
            ContentValues values=new ContentValues();
            values.put("scope",scope);values.put("payload",payload);values.put("updated",System.currentTimeMillis());
            db.beginTransaction();
            try{
                if(db.insertWithOnConflict("snapshots",null,values,SQLiteDatabase.CONFLICT_REPLACE)<0)return false;
                db.execSQL("DELETE FROM snapshots WHERE scope NOT IN (SELECT scope FROM snapshots ORDER BY updated DESC LIMIT 16)");
                db.setTransactionSuccessful();
                return true;
            }finally{db.endTransaction();}
        }catch(Exception ignored){return false;}
    }
    synchronized void remove(String scope){
        try{getWritableDatabase().delete("snapshots","scope=?",new String[]{scope});}catch(Exception ignored){}
    }
}
