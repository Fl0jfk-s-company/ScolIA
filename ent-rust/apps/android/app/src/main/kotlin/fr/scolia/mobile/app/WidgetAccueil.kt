package fr.scolia.mobile.app

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.widget.RemoteViews
import fr.scolia.mobile.core.Portail

/**
 * Widget de l'écran d'accueil du téléphone (socle 29, P16) : « 2 choses à faire », jamais un nom ni un titre de tâche. Seul ce
 * nombre est gardé, hors du cache chiffré ; il est effacé à la déconnexion. Le widget n'appelle jamais le serveur : il répète ce que
 * l'appli a lu à sa dernière ouverture.
 */
class WidgetAccueil : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val vue = RemoteViews(context.packageName, R.layout.widget_accueil)
        vue.setTextViewText(R.id.widget_texte, Portail.texteWidget(nombre(context)))
        val ouvrir = Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        vue.setOnClickPendingIntent(R.id.widget_racine, PendingIntent.getActivity(context, 0, ouvrir, PendingIntent.FLAG_IMMUTABLE))
        ids.forEach { manager.updateAppWidget(it, vue) }
    }

    companion object {
        private const val FICHIER = "widget_accueil"
        private const val CLE = "nombre"

        private fun nombre(context: Context): Long? =
            context.getSharedPreferences(FICHIER, Context.MODE_PRIVATE).getLong(CLE, -1).takeIf { it >= 0 }

        /** `null` : plus personne n'est connecté, le nombre est effacé. */
        fun ecrire(context: Context, nombre: Long?) {
            val e = context.getSharedPreferences(FICHIER, Context.MODE_PRIVATE).edit()
            (if (nombre == null) e.remove(CLE) else e.putLong(CLE, nombre)).apply()
            val manager = AppWidgetManager.getInstance(context) ?: return
            val ids = manager.getAppWidgetIds(ComponentName(context, WidgetAccueil::class.java))
            if (ids.isNotEmpty()) WidgetAccueil().onUpdate(context, manager, ids)
        }
    }
}
