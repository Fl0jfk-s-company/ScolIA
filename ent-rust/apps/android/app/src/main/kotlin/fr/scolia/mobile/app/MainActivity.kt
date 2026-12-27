package fr.scolia.mobile.app

import android.app.Application
import android.content.Intent
import android.os.Bundle
import android.os.SystemClock
import android.view.WindowManager
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.lifecycleScope
import fr.scolia.mobile.app.securite.Verrou
import fr.scolia.mobile.app.ui.RacineScolIA
import fr.scolia.mobile.app.ui.ThemeScolIA
import kotlinx.coroutines.launch

class ScolIAApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        fr.scolia.mobile.app.push.Notifieur.creerCanal(this)
        // Un push peut réveiller l'appli sans écran : Firebase doit être prêt dès le processus, sinon le message est perdu. Aucun
        // jeton n'est demandé ici (`firebase_messaging_auto_init_enabled` à false dans le manifeste) : seulement une fois connecté.
        fr.scolia.mobile.app.push.ConfigFcm.initialiser(this)
    }
}

/**
 * Activité unique. `FragmentActivity` pour `BiometricPrompt`.
 * `FLAG_SECURE` : pas de capture d'écran ni d'aperçu dans les applis récentes
 * (données d'élèves affichées).
 */
class MainActivity : FragmentActivity() {
    private val modele: AppModele by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
        enableEdgeToEdge()
        // Pas de retraitement du lien à chaque recréation (rotation, thème…).
        if (savedInstanceState == null) {
            traiterLien(intent)
            traiterPush(intent)
        }
        setContent {
            // La demande d'autorisation suit la connexion, sans attendre un retour dans l'appli.
            androidx.compose.runtime.LaunchedEffect(modele.etat) { demanderAutorisationNotifications() }
            ThemeScolIA { RacineScolIA(modele, onDeverrouiller = ::deverrouiller) }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        traiterLien(intent)
        traiterPush(intent)
    }

    override fun onResume() {
        super.onResume()
        ActiviteCourante.definir(this)
        modele.auPremierPlan()
        demanderAutorisationNotifications()
        // M5 : recalculé à chaque reprise (connexion fraîche comprise, réglage changé entre-temps).
        modele.appareilSansVerrou = Verrou(this).etat() == Verrou.Etat.AUCUN_VERROU_CONFIGURE
        // `verrouille` vaut déjà true au démarrage ; ici : retour après plus de 5 min.
        val depuis = modele.arrierePlanDepuis
        if (depuis != 0L && SystemClock.elapsedRealtime() - depuis > Verrou.DELAI_MS) {
            modele.verrouille = true
            modele.fichesHorsSession = false
        }
    }

    override fun onPause() {
        super.onPause()
        modele.arrierePlanDepuis = SystemClock.elapsedRealtime()
        ActiviteCourante.definir(null)
    }

    private fun deverrouiller() {
        val v = Verrou(this)
        when (v.etat()) {
            Verrou.Etat.DISPONIBLE -> lifecycleScope.launch { if (v.deverrouiller()) modele.verrouille = false }
            // Aucun verrouillage configuré sur l'appareil : on n'empêche pas l'usage (jeton chiffré), la coquille
            // le signale en bandeau (M5).
            Verrou.Etat.AUCUN_VERROU_CONFIGURE -> modele.verrouille = false
            // Capteur indisponible, état inconnu : on reste verrouillé.
            Verrou.Etat.INDISPONIBLE -> modele.erreur = "Déverrouillage impossible pour le moment. Réessayez."
        }
    }

    private val autorisationNotifications =
        registerForActivityResult(androidx.activity.result.contract.ActivityResultContracts.RequestPermission()) { }

    /** Android 13+ : une seule demande, juste après la connexion (jamais à l'ouverture, avant de savoir à quoi elles servent). */
    private fun demanderAutorisationNotifications() {
        if (android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.TIRAMISU) return
        if (!fr.scolia.mobile.app.push.ConfigFcm.disponible()) return
        if (modele.etat !is fr.scolia.mobile.core.EtatConnexion.Connecte) return
        if (fr.scolia.mobile.app.push.Notifieur.permissionAccordee(this)) return
        val prefs = getSharedPreferences("scolia_prefs", MODE_PRIVATE)
        if (prefs.getBoolean("notifications_demandees", false)) return
        prefs.edit().putBoolean("notifications_demandees", true).apply()
        autorisationNotifications.launch(android.Manifest.permission.POST_NOTIFICATIONS)
    }

    /** Toucher d'une notification : l'appli s'ouvre sur l'écran visé (`cible`), jamais sur un contenu du message. */
    private fun traiterPush(intent: Intent?) {
        val cible = intent?.getStringExtra(fr.scolia.mobile.core.OuverturePush.CLE) ?: return
        modele.ouvrirDepuisPush(cible)
        intent.removeExtra(fr.scolia.mobile.core.OuverturePush.CLE)
    }

    /** Lien d'invitation (App Link vérifié `https://<etab>.scolia.fr/rejoindre?invitation=…`). */
    private fun traiterLien(intent: Intent?) {
        val data = intent?.data ?: return
        if (intent.action == Intent.ACTION_VIEW) {
            modele.rattacher(data.toString())
            setIntent(Intent()) // consommé
        }
    }
}
