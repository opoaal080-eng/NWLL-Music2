package fun.nightwell.music;

import android.content.Context;
import android.content.SharedPreferences;
import org.json.JSONArray;
import org.json.JSONObject;

/** Versioned display metadata; separate from playback and library ownership. */
final class CatalogSyncCache {
    private static SharedPreferences prefs(Context context) {
        return context.getSharedPreferences("catalog-sync-v1",Context.MODE_PRIVATE);
    }
    static String scope(String origin,String owner) { return origin+"|"+owner; }
    static JSONObject load(Context context,String scope) {
        try { return new JSONObject(prefs(context).getString(scope,"{}")); }
        catch(Exception ignored) { return new JSONObject(); }
    }
    static boolean save(Context context,String scope,JSONObject state) {
        return prefs(context).edit().putString(scope,state.toString()).commit();
    }
    static long lyricRevision(Context context,String origin,String id) {
        return prefs(context).getLong("lyrics|"+origin+"|"+id,0L);
    }
    static void markLyrics(Context context,String origin,String id,long revision) {
        if(revision>lyricRevision(context,origin,id))prefs(context).edit().putLong("lyrics|"+origin+"|"+id,revision).apply();
    }
    static JSONObject merge(JSONObject row,JSONObject records) {
        if(row==null||records==null)return row;
        JSONObject fresh=records.optJSONObject(row.optString("id"));
        if(fresh==null||row.optLong("catalog_revision",0)>fresh.optLong("catalog_revision",0))return row;
        try {
            JSONObject result=new JSONObject(row.toString());
            for(String key:new String[]{"title","artist","album","explicit","cover_url","artist_image_url","metadata_artist","metadata_title","performer","artist_credit","uploader","_raw_title","_raw_artist","_artist_checked","_artist_version","catalog_revision"}){
                if(fresh.has(key))result.put(key,fresh.opt(key));else result.remove(key);
            }
            return result;
        }catch(Exception ignored){return row;}
    }
    /** Independent copy for a background attribution pass; do not mutate a UI list. */
    static JSONArray reconciled(JSONArray rows,JSONObject records) {
        JSONArray merged=merge(rows,records), result=new JSONArray();
        for(int i=0;i<merged.length();i++){
            if(Thread.currentThread().isInterrupted())return merged;
            JSONObject row=merged.optJSONObject(i);
            if(row!=null)try{result.put(new JSONObject(row.toString()));}catch(Exception ignored){result.put(row);}
        }
        ArtistReferenceIndex.correct(result);
        return result;
    }
    static JSONArray merge(JSONArray rows,JSONObject records) {
        if(rows==null)return new JSONArray();
        if(records==null||records.length()==0)return rows;
        JSONArray result=new JSONArray();
        for(int i=0;i<rows.length();i++){JSONObject row=rows.optJSONObject(i);if(row!=null)result.put(merge(row,records));}
        return result;
    }
}
