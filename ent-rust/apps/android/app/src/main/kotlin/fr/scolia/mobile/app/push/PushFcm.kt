package fr.scolia.mobile.app.push

import android.Manifest
import android.annotation.SuppressLint
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import com.google.firebase.FirebaseApp
import com.google.firebase.FirebaseOptions
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import fr.scolia.mobile.app.BuildConfig
import fr.scolia.mobile.app.MainActivity
import fr.scolia.mobile.core.FournisseurPush
import fr.scolia.mobile.core.OuverturePush
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlin.coroutines.resume

/**
 * Configuration Firebase fournie au build (voir `build.gradle.kts`). Sans les quatre valeurs, aucune notification :
 * l'appli ne contacte pas Google et `FournisseurPushFcm` rend `null` (le reste de l'appli n'en dépend pas).
 */
object ConfigFcm {
    fun options(): FirebaseOptions? {
        val (cle, appId, projet, emetteur) = listOf(BuildConfig.FCM_API_KEY, BuildConfig.FCM_APP_ID, BuildConfig.FCM_PROJECT_ID, BuildConfig.FCM_SENDER_ID)
        if (listOf(cle, appId, projet, emetteur).any { it.isBlank() }) return null
        return FirebaseOptions.Builder().setApiKey(cle).setApplicationId(appId).setProjectId(projet).setGcmSenderId(emetteur).build()
    }

    fun disponible(): Boolean = options() != null

    /** Initialise Firebase une seule fois ; `false` si la configuration manque. */
    fun initialiser(contexte: Context): Boolean {
        val o = options() ?: return false
        if (FirebaseApp.getApps(contexte).isEmpty()) FirebaseApp.initializeApp(contexte, o)
        return true
    }
}

/** Jeton d'appareil Google, remis au serveur à la connexion et à chaque retour dans l'appli (`ServiceConnexion`). */
class FournisseurPushFcm(private val contexte: Context) : FournisseurPush {
    override val plateforme: String = "android"

    override suspend fun jetonAppareil(): String? {
        if (!ConfigFcm.initialiser(contexte)) return null
        return suspendCancellableCoroutine { suite ->
            FirebaseMessaging.getInstance().token.addOnCompleteListener { t ->
                if (suite.isActive) suite.resume(if (t.isSuccessful) t.result?.takeIf { it.isNotBlank() } else null)
            }
        }
    }
}

/** Passerelle du service Firebase (hors du cycle de vie de l'appli) vers le modèle de l'appli. */
object RelaisPush {
    @Volatile
    var surJetonRenouvele: (() -> Unit)? = null
}

/** Canal et affichage des notifications : texte toujours neutre (les données du message ne servent qu'à ouvrir un écran). */
object Notifieur {
    const val CANAL = "scolia_general"

    fun creerCanal(contexte: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val nm = contexte.getSystemService(NotificationManager::class.java) ?: return
        val canal = NotificationChannel(CANAL, "Messages de l'établissement", NotificationManager.IMPORTANCE_HIGH).apply {
            description = "Avis de ScolIA. Le détail se lit dans l'appli."
            // Écran verrouillé : pas de contenu (le texte est déjà neutre ; ceci empêche aussi un futur texte détaillé).
            lockscreenVisibility = android.app.Notification.VISIBILITY_PRIVATE
        }
        nm.createNotificationChannel(canal)
    }

    fun permissionAccordee(contexte: Context): Boolean =
        Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
            ContextCompat.checkSelfPermission(contexte, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    /** Premier plan : Firebase ne dessine rien, c'est à l'appli de le faire. */
    @SuppressLint("MissingPermission")
    fun afficher(contexte: Context, cible: String?) {
        if (!permissionAccordee(contexte)) return
        creerCanal(contexte)
        val ouvrir = Intent(contexte, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
            putExtra(OuverturePush.CLE, cible ?: "notifications")
        }
        val pending = PendingIntent.getActivity(contexte, 0, ouvrir, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val n = NotificationCompat.Builder(contexte, CANAL)
            .setSmallIcon(android.R.drawable.stat_notify_chat)
            .setContentTitle(OuverturePush.TITRE)
            .setContentText(OuverturePush.TEXTE)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setAutoCancel(true)
            .setContentIntent(pending)
            .build()
        NotificationManagerCompat.from(contexte).notify(1, n)
    }
}

class ScolIAMessagingService : FirebaseMessagingService() {
    override fun onNewToken(token: String) {
        // Le jeton lui-même n'est pas gardé ici : l'appli le relit auprès de Firebase au moment de s'inscrire.
        RelaisPush.surJetonRenouvele?.invoke()
    }

    override fun onMessageReceived(message: RemoteMessage) {
        Notifieur.afficher(this, message.data[OuverturePush.CLE])
    }
}
