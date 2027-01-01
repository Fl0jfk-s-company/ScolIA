package fr.scolia.mobile.app

import android.app.Activity
import android.app.Application
import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import fr.scolia.mobile.app.securite.CacheChiffre
import fr.scolia.mobile.app.securite.CoffreKeystore
import fr.scolia.mobile.app.securite.MemoirePushPrefs
import fr.scolia.mobile.app.securite.PasskeyAndroid
import fr.scolia.mobile.app.securite.SignataireKeystore
import fr.scolia.mobile.core.passerEnPostePartage
import fr.scolia.mobile.core.ApiClient
import fr.scolia.mobile.core.AppelsVoyage
import fr.scolia.mobile.core.Dictionnaire
import fr.scolia.mobile.core.DureeCache
import fr.scolia.mobile.core.EnvoiAppels
import fr.scolia.mobile.core.aFaire
import fr.scolia.mobile.core.dictionnairePortail
import fr.scolia.mobile.core.envoyerAppelsEtape
import fr.scolia.mobile.core.envoyerEnAttente
import fr.scolia.mobile.core.FicheAppelVoyage
import fr.scolia.mobile.core.JournalAppelsVoyage
import fr.scolia.mobile.core.ClesIntention
import fr.scolia.mobile.core.CoffreFichesSecours
import fr.scolia.mobile.core.fichesSecours
import fr.scolia.mobile.core.EntreeCache
import fr.scolia.mobile.core.AppelHorsLigne
import fr.scolia.mobile.core.JournalAppelHorsLigne
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.LecteurHorsLigne
import fr.scolia.mobile.core.InvitationAgentAcceptation
import fr.scolia.mobile.core.InvitationAgentAcceptee
import fr.scolia.mobile.core.InvitationAgentApercu
import fr.scolia.mobile.core.LecteurRattachement
import fr.scolia.mobile.core.mesurerPortail
import fr.scolia.mobile.core.SessionPortail
import fr.scolia.mobile.core.sessionPortail
import fr.scolia.mobile.core.ParcoursInvitation
import fr.scolia.mobile.core.PasskeyChallenge
import fr.scolia.mobile.core.Rattachement
import fr.scolia.mobile.core.ServiceConnexion
import fr.scolia.mobile.core.TransportHttps
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import java.lang.ref.WeakReference

/** Activité au premier plan (nécessaire à Credential Manager), sans fuite mémoire. */
object ActiviteCourante {
    private var ref: WeakReference<Activity>? = null
    fun definir(a: Activity?) {
        ref = a?.let { WeakReference(it) }
    }
    fun exiger(): Activity = ref?.get() ?: error("Aucune activité au premier plan.")
}

/** Établissements mémorisés (non secrets) et dernier e-mail utilisé (D-011 : e-mail mémorisé). */
private class Preferences(context: Context) {
    private val p = context.getSharedPreferences("scolia_prefs", Context.MODE_PRIVATE)
    private val json = Json { ignoreUnknownKeys = true }

    @Serializable
    data class R(val baseUrl: String, val slug: String, val nom: String? = null, val etab: String? = null)

    fun rattachements(): List<Rattachement> = try {
        json.decodeFromString(ListSerializer(R.serializer()), p.getString("rattachements", "[]")!!)
            .map { Rattachement(it.baseUrl, it.slug, it.nom, null, it.etab) }
    } catch (e: Exception) {
        emptyList()
    }

    fun sauver(liste: List<Rattachement>) {
        val r = liste.map { R(it.baseUrl, it.slug, it.nom, it.etablissementIdLabo) }
        p.edit().putString("rattachements", json.encodeToString(ListSerializer(R.serializer()), r)).apply()
    }

    var actif: String?
        get() = p.getString("actif", null)
        set(v) = p.edit().putString("actif", v).apply()

    var postePartage: Boolean
        get() = p.getBoolean("poste_partage", false)
        set(v) = p.edit().putBoolean("poste_partage", v).apply()

    var dernierEmail: String?
        get() = p.getString("email", null)
        set(v) = p.edit().putString("email", v).apply()
}

/** Invitation d'agent ouverte par un lien (MB3c) : le jeton ne vit qu'en mémoire, jamais sur disque. */
data class InvitationEnCours(
    val jeton: String,
    val apercu: InvitationAgentApercu? = null,
    val acceptee: InvitationAgentAcceptee? = null,
) {
    override fun toString() = "InvitationEnCours(<masqué>)"
}

/** État global de l'appli : établissement actif, session, verrou. */
class AppModele(app: Application) : AndroidViewModel(app) {
    private val prefs = Preferences(app)
    private val cache = CacheChiffre(app)
    val lecteurLiens = LecteurRattachement(BuildConfig.DOMAINE_SCOLIA, BuildConfig.MODE_LABO)

    var rattachements by mutableStateOf(prefs.rattachements())
        private set
    var actif by mutableStateOf(rattachements.firstOrNull { it.baseUrl == prefs.actif } ?: rattachements.firstOrNull())
        private set
    var etat by mutableStateOf<EtatConnexion>(EtatConnexion.Deconnecte)
        private set
    var verrouille by mutableStateOf(true)
    var occupe by mutableStateOf(false)
        private set
    var erreur by mutableStateOf<String?>(null)
    var invitation by mutableStateOf<InvitationEnCours?>(null)
        private set
    /** M5 (MB1) : aucun code ni biométrie sur l'appareil ; la coquille l'affiche en bandeau. */
    var appareilSansVerrou by mutableStateOf(false)
    val dernierEmail: String? get() = prefs.dernierEmail

    /** MB12 : appareil partagé entre agents (session courte, adresse non retenue). */
    var postePartage by mutableStateOf(prefs.postePartage)
        private set

    fun reglerPostePartage(v: Boolean) = action {
        if (v) client!!.passerEnPostePartage()
        prefs.postePartage = v
        postePartage = v
    }

    private suspend fun appliquerPostePartage() {
        if (prefs.postePartage && etat is EtatConnexion.Connecte) client!!.passerEnPostePartage()
    }

    var client: ApiClient? = null
        private set
    /** Clés d'idempotence gardées par intention pour les nouveaux essais (§5.5). */
    val cles = ClesIntention()

    /** M12 : brouillon d'une réponse, gardé chiffré sur le téléphone (24 h au plus, effacé à la déconnexion). */
    private fun cleBrouillon(filId: String) =
        "brouillon-msg:${(etat as? EtatConnexion.Connecte)?.me?.userId ?: ""}:$filId"

    fun brouillonMessage(filId: String): String =
        cache.lire(cleBrouillon(filId))?.takeUnless { it.echue(System.currentTimeMillis()) }?.json ?: ""

    fun garderBrouillonMessage(filId: String, texte: String) {
        if (texte.isBlank()) {
            cache.effacer(cleBrouillon(filId))
        } else {
            val maintenant = System.currentTimeMillis()
            cache.ecrire(cleBrouillon(filId), EntreeCache(texte, maintenant, maintenant + DureeCache.MAX_MS))
        }
    }

    /** SOC-303 : brouillon d'un signalement non envoyé, chiffré, 24 h au plus, effacé à l'envoi et à la déconnexion. */
    private fun cleBrouillonPreoccupation() =
        fr.scolia.mobile.core.SuiviPersonnel.cleBrouillon((etat as? EtatConnexion.Connecte)?.me?.userId ?: "")

    fun brouillonPreoccupation(): String =
        cache.lire(cleBrouillonPreoccupation())?.takeUnless { it.echue(System.currentTimeMillis()) }?.json ?: ""

    fun garderBrouillonPreoccupation(texte: String) {
        if (texte.isBlank()) {
            cache.effacer(cleBrouillonPreoccupation())
        } else {
            val maintenant = System.currentTimeMillis()
            cache.ecrire(cleBrouillonPreoccupation(), EntreeCache(texte, maintenant, maintenant + DureeCache.MAX_MS))
        }
    }

    /**
     * AS10 : gestes d'appel pris sans réseau, gardés chiffrés sur le téléphone jusqu'à minuit, effacés à la fin de la session
     * (R-AS32). Lu au démarrage, réécrit après chaque geste ou envoi.
     */
    val journalAppel = JournalAppelHorsLigne()

    /** Exclusions de cours dont l'envoi a échoué (élève → nom) : en mémoire seulement, rappelées sur l'écran d'appel. */
    val exclusionsNonTransmises = androidx.compose.runtime.mutableStateMapOf<String, String>()

    /** Pointages de retenue pris sans réseau : mêmes règles que le journal d'appel (chiffré, minuit, fin de session). */
    val journalRetenue = fr.scolia.mobile.core.JournalRetenue()

    fun enregistrerJournalRetenue() {
        if (journalRetenue.nbEnAttente() == 0) {
            cache.effacer(CLE_JOURNAL_RETENUE)
            return
        }
        val minuit = java.time.LocalDate.now().plusDays(1).atStartOfDay(java.time.ZoneId.systemDefault()).toInstant().toEpochMilli()
        cache.ecrire(CLE_JOURNAL_RETENUE, EntreeCache(journalRetenue.exporter(), System.currentTimeMillis(), minuit))
    }

    private fun relireJournalRetenue() {
        val e = cache.lire(CLE_JOURNAL_RETENUE) ?: return
        if (e.echue(System.currentTimeMillis()) || runCatching { journalRetenue.importer(e.json) }.isFailure) cache.effacer(CLE_JOURNAL_RETENUE)
    }

    /** Garde les listes d'appel du jour (chiffrées, jusqu'à minuit) ; sans réseau ou sans droit, rien ne change. */
    suspend fun preparerAppels() {
        val l = lecteur ?: return
        try {
            l.lire(AppelHorsLigne.CHEMIN_PREPARATION, AppelHorsLigne.listePreparee)
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            // Préparation de confort : l'écran d'appel dit lui-même ce qui ne marche pas.
        }
    }

    fun enregistrerJournalAppel() {
        if (journalAppel.nbEnAttente() == 0) {
            cache.effacer(CLE_JOURNAL_APPEL)
            return
        }
        val maintenant = System.currentTimeMillis()
        val minuit = java.time.LocalDate.now().plusDays(1).atStartOfDay(java.time.ZoneId.systemDefault()).toInstant().toEpochMilli()
        cache.ecrire(CLE_JOURNAL_APPEL, EntreeCache(journalAppel.exporter(), maintenant, minuit))
    }

    private fun relireJournalAppel() {
        val e = cache.lire(CLE_JOURNAL_APPEL) ?: return
        if (e.echue(System.currentTimeMillis())) {
            cache.effacer(CLE_JOURNAL_APPEL)
            return
        }
        try {
            journalAppel.importer(e.json)
        } catch (x: Exception) {
            cache.effacer(CLE_JOURNAL_APPEL)
        }
    }

    /** `garderExamen` : session expirée, les pointages d'examen non partis restent sur le téléphone pour la même personne. */
    private fun effacerJournalAppel(garderExamen: Boolean = false) {
        journalAppel.toutEffacer()
        journalRetenue.toutEffacer()
        cache.effacer(CLE_JOURNAL_RETENUE)
        exclusionsNonTransmises.clear()
        cache.effacer(CLE_JOURNAL_APPEL)
        journalNuit.importer("[]")
        cache.effacer("journal-appel-nuit")
        journalExamen.vider()
        if (!garderExamen) cleJournalExamen()?.let { cache.effacer(it) }
        effacerSelf()
        effacerVoyages()
    }

    /** Appel de nuit à l'internat (I10) : pointages pris sans réseau, chiffrés sur le téléphone, 24 h au plus. */
    val journalNuit = fr.scolia.mobile.core.JournalAppelNuit()

    fun enregistrerJournalNuit() {
        if (journalNuit.enAttente().isEmpty()) {
            cache.effacer("journal-appel-nuit")
            return
        }
        val maintenant = System.currentTimeMillis()
        cache.ecrire("journal-appel-nuit", EntreeCache(journalNuit.exporter(), maintenant, maintenant + DureeCache.MAX_MS))
    }

    fun relireJournalNuit() {
        if (journalNuit.enAttente().isNotEmpty()) return
        val e = cache.lire("journal-appel-nuit") ?: return
        if (e.echue(System.currentTimeMillis()) || runCatching { journalNuit.importer(e.json) }.isFailure) {
            cache.effacer("journal-appel-nuit")
        }
    }

    /** Émargement d'examen (EXA-421) : gestes pris sans réseau, chiffrés sur le téléphone, 48 h au plus (délai du serveur). */
    val journalExamen = fr.scolia.mobile.core.JournalExamen()

    /** Une copie par personne et par établissement : nul hors session. */
    private fun cleJournalExamen(): String? = proprietaireFiches()?.let { "$CLE_JOURNAL_EXAMEN|$it" }

    fun enregistrerJournalExamen() {
        val cle = cleJournalExamen() ?: return
        if (journalExamen.enAttente().isEmpty()) {
            cache.effacer(cle)
            return
        }
        val maintenant = System.currentTimeMillis()
        val duree = 2 * DureeCache.MAX_MS
        cache.ecrire(cle, EntreeCache(journalExamen.exporter(), maintenant, maintenant + duree, duree))
    }

    fun relireJournalExamen() {
        if (journalExamen.enAttente().isNotEmpty()) return
        val cle = cleJournalExamen() ?: return
        val e = cache.lire(cle) ?: return
        if (e.echue(System.currentTimeMillis()) || runCatching { journalExamen.importer(e.json) }.isFailure) {
            cache.effacer(cle)
        }
    }

    /** Self sans réseau (socle 40, R10) : passages gardés (48 h) et liste du jour, chiffrés sur le téléphone. */
    val journalSelf = fr.scolia.mobile.core.JournalSelf()

    fun enregistrerJournalSelf() {
        if (journalSelf.enAttente().isEmpty()) {
            cache.effacer(CLE_JOURNAL_SELF)
            return
        }
        val maintenant = System.currentTimeMillis()
        val duree = fr.scolia.mobile.core.SelfRestauration.VALIDITE_GESTE_S * 1000
        cache.ecrire(CLE_JOURNAL_SELF, EntreeCache(journalSelf.exporter(), maintenant, maintenant + duree, duree))
    }

    fun relireJournalSelf() {
        if (journalSelf.enAttente().isNotEmpty()) return
        val e = cache.lire(CLE_JOURNAL_SELF) ?: return
        if (e.echue(System.currentTimeMillis()) || runCatching { journalSelf.importer(e.json) }.isFailure) {
            cache.effacer(CLE_JOURNAL_SELF)
        }
    }

    /** La liste du jour du self, effacée à la fin du jour (`expireMs`, donné par le serveur). */
    fun garderListeSelf(json: String, expireMs: Long) {
        cache.ecrire(CLE_LISTE_SELF, EntreeCache(json, System.currentTimeMillis(), expireMs))
    }

    fun listeSelfGardee(): String? {
        val e = cache.lire(CLE_LISTE_SELF) ?: return null
        if (e.echue(System.currentTimeMillis())) {
            cache.effacer(CLE_LISTE_SELF)
            return null
        }
        return e.json
    }

    fun effacerListeSelf() = cache.effacer(CLE_LISTE_SELF)

    private fun effacerSelf() {
        journalSelf.vider()
        cache.effacer(CLE_JOURNAL_SELF)
        cache.effacer(CLE_LISTE_SELF)
        // Le QR d'un élève ne reste pas sur un téléphone partagé après sa déconnexion.
        cache.effacer(CLE_QR_REPAS)
    }

    /** QR de repas de l'élève, gardés quelques jours pour le présenter sans réseau. */
    fun garderQrRepas(json: String) {
        val maintenant = System.currentTimeMillis()
        val duree = 5L * 24 * 3600 * 1000
        cache.ecrire(CLE_QR_REPAS, EntreeCache(json, maintenant, maintenant + duree, duree))
    }

    fun qrRepasGardes(): String? = cache.lire(CLE_QR_REPAS)?.takeUnless { it.echue(System.currentTimeMillis()) }?.json

    /**
     * Voyages (VOY-203, CV-41) : appels d'étape pris sans réseau et fiches d'appel, gardés chiffrés jusqu'à 14 jours (un séjour
     * sans réseau), effacés à la fin de la session.
     */
    val journalAppelsVoyage = JournalAppelsVoyage()

    fun enregistrerJournalAppelsVoyage() {
        if (journalAppelsVoyage.estVide()) {
            cache.effacer(AppelsVoyage.CLE_JOURNAL)
            return
        }
        val maintenant = System.currentTimeMillis()
        cache.ecrire(
            AppelsVoyage.CLE_JOURNAL,
            EntreeCache(journalAppelsVoyage.exporter(), maintenant, maintenant + DureeCache.PLAFOND_VOYAGE_MS, DureeCache.PLAFOND_VOYAGE_MS),
        )
    }

    private fun relireJournalAppelsVoyage() {
        val e = cache.lire(AppelsVoyage.CLE_JOURNAL) ?: return
        if (e.echue(System.currentTimeMillis())) {
            cache.effacer(AppelsVoyage.CLE_JOURNAL)
            return
        }
        try {
            journalAppelsVoyage.importer(e.json)
        } catch (x: Exception) {
            cache.effacer(AppelsVoyage.CLE_JOURNAL)
        }
    }

    /**
     * Envoie les appels en attente de **toutes** les sorties, même terminées. Appelé à l'ouverture, au retour au premier plan
     * et par l'écran Voyages ; sur erreur, rien ne quitte le téléphone.
     */
    suspend fun envoyerAppelsVoyage(): EnvoiAppels {
        val c = client ?: return EnvoiAppels()
        if (etat !is EtatConnexion.Connecte || journalAppelsVoyage.nbEnAttente() == 0) return EnvoiAppels()
        val e = journalAppelsVoyage.envoyerEnAttente({ sortie, lot -> c.envoyerAppelsEtape(sortie, lot) }, ::enregistrerJournalAppelsVoyage)
        when (val x = e.erreur) {
            is ErreurApi.NonAuthentifie -> sessionPerdue()
            is ErreurApi.AppliTropAncienne -> fr.scolia.mobile.app.ui.MiseAJour.exiger(x.message)
            else -> {}
        }
        return e
    }

    private fun envoyerAppelsVoyageEnFond() {
        viewModelScope.launch {
            try {
                envoyerAppelsVoyage()
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                // Envoi de fond : les appels restent sur le téléphone, l'écran Voyages dira l'erreur.
            }
        }
    }

    /** Fiche d'appel en cache (hors ligne), `null` si absente ou échue. */
    fun ficheAppelEnCache(sortieId: String): Pair<FicheAppelVoyage, Long>? {
        val e = cache.lire(AppelsVoyage.cleFiche(sortieId)) ?: return null
        if (e.echue(System.currentTimeMillis())) {
            cache.effacer(AppelsVoyage.cleFiche(sortieId))
            return null
        }
        return try {
            kotlinx.serialization.json.Json { ignoreUnknownKeys = true }.decodeFromString(FicheAppelVoyage.serializer(), e.json) to e.horodatageMs
        } catch (x: Exception) {
            cache.effacer(AppelsVoyage.cleFiche(sortieId))
            null
        }
    }

    fun garderFicheAppel(f: FicheAppelVoyage, brut: String) {
        val maintenant = System.currentTimeMillis()
        cache.ecrire(AppelsVoyage.cleFiche(f.sortieId), AppelsVoyage.entreeFiche(f, brut, maintenant))
        // Index des sorties dont la fiche est sur le téléphone : l'écran hors ligne n'a pas la liste du serveur.
        val index = (fichesAppelEnCache().filter { it.first != f.sortieId } + (f.sortieId to f.titre)).takeLast(20)
        cache.ecrire(
            AppelsVoyage.CLE_INDEX,
            EntreeCache(AppelsVoyage.encoderIndex(index), maintenant, maintenant + DureeCache.PLAFOND_VOYAGE_MS, DureeCache.PLAFOND_VOYAGE_MS),
        )
    }

    /** Sorties dont la fiche d'appel est encore valide sur le téléphone : (identifiant, titre). */
    fun fichesAppelEnCache(): List<Pair<String, String>> {
        val e = cache.lire(AppelsVoyage.CLE_INDEX) ?: return emptyList()
        if (e.echue(System.currentTimeMillis())) return emptyList()
        return AppelsVoyage.decoderIndex(e.json).filter { ficheAppelEnCache(it.first) != null }
    }

    /**
     * Santé (SAN-223) : fiches d'urgence des sorties que j'encadre, dans le même cache chiffré (clé Keystore, hors sauvegarde),
     * effacées à l'heure donnée par le serveur, à la fin de la session et, avec le réseau, à la clôture ou au retrait.
     */
    val coffreFiches = CoffreFichesSecours(cache)

    /** Incrémenté à chaque changement du coffre, pour faire relire les écrans. */
    var versionFiches by mutableStateOf(0)
        private set

    /** Fiches ouvertes sans session active (pas de réseau au démarrage), après déverrouillage de l'appareil. */
    var fichesHorsSession by mutableStateOf(false)

    private fun proprietaireFiches(): String? {
        val base = actif?.baseUrl ?: return null
        val me = (etat as? EtatConnexion.Connecte)?.me ?: return null
        return "$base|${me.userId}"
    }

    /** Mes fiches ; hors session : celles gardées pour cet établissement (la déconnexion et le 401 les ont sinon effacées). */
    fun prefixeFiches(): String = proprietaireFiches() ?: "${actif?.baseUrl}|"

    /** `false` : l'heure d'effacement est passée, rien n'est gardé. Les erreurs du serveur remontent à l'écran. */
    suspend fun telechargerFiches(sortieId: String): Boolean {
        val c = client ?: return false
        val proprietaire = proprietaireFiches() ?: return false
        val r = c.fichesSecours(sortieId)
        // La session a pu finir pendant la requête : on ne garde rien après un effacement.
        if (proprietaireFiches() != proprietaire) return false
        val garde = coffreFiches.garder(proprietaire, r)
        versionFiches++
        return garde
    }

    fun effacerFiches(sortieId: String) {
        coffreFiches.effacer(sortieId)
        versionFiches++
    }

    suspend fun verifierFiches() {
        val c = client ?: return
        if (etat !is EtatConnexion.Connecte) return
        try {
            if (coffreFiches.verifier(prefixeFiches(), c)) versionFiches++
        } catch (e: ErreurApi.NonAuthentifie) {
            sessionPerdue()
        } catch (e: ErreurApi.AppliTropAncienne) {
            fr.scolia.mobile.app.ui.MiseAJour.exiger(e.message)
        }
    }

    private fun verifierFichesEnFond() {
        viewModelScope.launch {
            try {
                verifierFiches()
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                // Vérification de fond : l'heure d'effacement reste la limite.
            }
        }
    }

    private fun effacerVoyages() {
        coffreFiches.toutEffacer()
        fichesHorsSession = false
        versionFiches++
        journalAppelsVoyage.toutEffacer()
        cache.effacer(AppelsVoyage.CLE_JOURNAL)
        cache.effacer(AppelsVoyage.CLE_INDEX)
    }
    var lecteur: LecteurHorsLigne? = null
        private set
    private var service: ServiceConnexion? = null

    /** `X-ScolIA-Appli` : plateforme et version, aucun identifiant d'appareil (§5.2). */
    private val appli = ApiClient.valeurAppli("android", BuildConfig.VERSION_NAME, BuildConfig.VERSION_CODE.toLong())

    private fun transport() = TransportHttps(
        userAgent = "ScolIA-Android/${BuildConfig.VERSION_NAME}",
        // Texte clair seulement vers le labo local, en debug (la configuration réseau release le refuse aussi).
        autoriserHttp = BuildConfig.MODE_LABO,
    )

    init {
        // DA1 : aucune lecture échue ne survit au démarrage.
        cache.purgerEchues(System.currentTimeMillis())
        relireJournalAppel()
        relireJournalRetenue()
        relireJournalAppelsVoyage()
        // Session mobile existante (jeton au coffre) : reprise directe, verrou biométrique ensuite.
        actif?.let {
            configurer(it)
            reprendre()
        }
    }

    /** Branchement de test (Robolectric) : client et lecteur factices, sans Keystore ni réseau. */
    internal fun brancherPourTest(r: Rattachement, c: ApiClient, l: LecteurHorsLigne, e: EtatConnexion, verrou: Boolean = false) {
        rattachements = listOf(r)
        actif = r
        client = c
        lecteur = l
        etat = e
        verrouille = verrou
    }

    private fun configurer(r: Rattachement) {
        val coffre = CoffreKeystore(getApplication(), r.baseUrl)
        val c = ApiClient(
            r.baseUrl, transport(), coffre::lire, r.etablissementIdLabo, appli,
            signataire = SignataireKeystore { ActiviteCourante.exiger() as androidx.fragment.app.FragmentActivity },
        )
        client = c
        service = ServiceConnexion(
            c,
            coffre,
            cache,
            PasskeyAndroid(ActiviteCourante::exiger),
            push = fr.scolia.mobile.app.push.FournisseurPushFcm(getApplication()),
            memoirePush = MemoirePushPrefs(getApplication(), r.baseUrl),
            rpId = BuildConfig.DOMAINE_SCOLIA,
        )
        lecteur = LecteurHorsLigne(c, cache, {
            val me = (etat as? EtatConnexion.Connecte)?.me
            "${r.baseUrl}|${me?.userId}"
        }, baux = fr.scolia.mobile.core.Baux(c))
    }

    /** Signature d'un défi passkey du serveur (mandat SEPA) avec la passkey de l'appareil. */
    suspend fun signerDefi(options: kotlinx.serialization.json.JsonObject) = service!!.signerDefi(options)

    /** Lien d'invitation, QR code ou saisie. Vérifie l'établissement auprès du serveur. */
    fun rattacher(saisie: String) = action {
        when (val r = lecteurLiens.lire(saisie)) {
            is LecteurRattachement.Resultat.Refuse -> erreur = r.raison
            is LecteurRattachement.Resultat.Ok -> {
                val brut = r.rattachement
                val sonde = ApiClient(brut.baseUrl, transport(), { null }, brut.etablissementIdLabo, appli)
                val nom = try {
                    sonde.etablissementDeLAdresse().nom
                } catch (e: ErreurApi.Introuvable) {
                    if (brut.etablissementIdLabo == null) throw ErreurApi.Introuvable("Établissement inconnu à cette adresse.")
                    brut.nom
                }
                val ok = brut.copy(nom = nom)
                rattachements = rattachements.filter { it.baseUrl != ok.baseUrl } + ok
                prefs.sauver(rattachements)
                // M2 (MB1) : le code d'invitation n'est ni gardé ni envoyé tant que le serveur n'a pas de route
                // d'activation par invitation ; l'activation du compte se fait sur le web (lien reçu).
                choisir(ok)
                // MB3c : un lien d'invitation d'agent (jeton de forme exacte) ouvre l'écran d'acceptation.
                ok.invitation?.takeIf { ParcoursInvitation.jetonValide(it) }?.let { ouvrirInvitation(it.trim()) }
            }
        }
    }

    /** Aperçu sans effet de l'invitation ; toute invitation non valide reçoit la même réponse du serveur. */
    fun ouvrirInvitation(jeton: String) {
        invitation = InvitationEnCours(jeton)
        action {
            val a = client!!.consulterInvitationAgent(jeton)
            invitation = InvitationEnCours(jeton, apercu = a)
        }
    }

    /** Nouvelle identité : sans session. Identité existante : avec la session de ce compte et confirmation explicite. */
    fun accepterInvitation(corps: InvitationAgentAcceptation) = action {
        val inv = invitation ?: return@action
        val r = client!!.accepterInvitationAgent(corps, authentifie = corps.confirmerRattachement)
        invitation = inv.copy(acceptee = r)
    }

    fun fermerInvitation() {
        invitation = null
        erreur = null
    }

    fun choisir(r: Rattachement) {
        // 426 : propre à un serveur ; changer d'établissement repart sans l'écran de mise à jour.
        fr.scolia.mobile.app.ui.MiseAJour.reinitialiser()
        actif = r
        prefs.actif = r.baseUrl
        oublierPortail()
        etat = EtatConnexion.Deconnecte
        configurer(r)
        reprendre()
    }

    /** Retire l'établissement : session révoquée (si possible), jeton, cache et e-mail effacés. */
    fun oublierEtablissement(r: Rattachement) {
        val s = if (actif?.baseUrl == r.baseUrl) service else null
        val coffre = CoffreKeystore(getApplication(), r.baseUrl)
        viewModelScope.launch {
            s?.deconnexion() // révocation côté serveur au mieux (le jeton est lu avant effacement)
            coffre.effacer()
            effacerJournalAppel()
            cache.toutEffacer()
            MemoirePushPrefs(getApplication(), r.baseUrl).effacer()
        }
        prefs.dernierEmail = null
        rattachements = rattachements.filter { it.baseUrl != r.baseUrl }
        prefs.sauver(rattachements)
        if (actif?.baseUrl == r.baseUrl) {
            actif = rattachements.firstOrNull()
            oublierPortail()
            etat = EtatConnexion.Deconnecte
            actif?.let { configurer(it) }
        }
    }

    private var reprise: kotlinx.coroutines.Job? = null

    /** Gestes et lectures gardés sur le téléphone et non envoyés (écran « Sur ce téléphone »). */
    fun gestesNonEnvoyes(): Int {
        relireJournalNuit()
        relireJournalExamen()
        return journalAppel.nbEnAttente() + journalRetenue.nbEnAttente() + journalAppelsVoyage.nbEnAttente() +
            journalNuit.enAttente().size + journalExamen.enAttente().size
    }

    /** Non nul : une déconnexion demandée attend confirmation, avec ce nombre de gestes pas encore envoyés. */
    var deconnexionAConfirmer by mutableStateOf<Int?>(null)

    /** MB7 : tout effacer (ordre à distance, ou geste de la personne) : lectures, journaux et fiches de secours. */
    fun effacerHorsLigne() {
        effacerJournalAppel()
        cache.toutEffacer()
    }

    /** MB7 : la direction a ordonné d'effacer ce téléphone. */
    private suspend fun executerPurgesEnFond() {
        val c = client ?: return
        if (etat !is EtatConnexion.Connecte) return
        try {
            if (fr.scolia.mobile.core.Baux.executerPurges(c, ::effacerHorsLigne) > 0) {
                erreur = "Les données hors ligne de ce téléphone ont été effacées à la demande de l'établissement."
            }
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: ErreurApi) {
            // Réseau ou serveur indisponible : l'ordre reste en attente, il sera repris à la prochaine ouverture.
        }
    }

    /** Reprise de session ; annule une reprise en cours pour un autre établissement. */
    fun reprendre() {
        reprise?.cancel()
        lecteur?.purger()
        val s = service
        val cible = actif?.baseUrl
        reprise = viewModelScope.launch {
            try {
                val e = s?.reprendre() ?: EtatConnexion.Deconnecte
                if (actif?.baseUrl == cible) etat = e
                executerPurgesEnFond()
                envoyerAppelsVoyageEnFond()
                verifierFichesEnFond()
            } catch (e: ErreurApi.HorsLigne) {
                erreur = "Pas de connexion au serveur. Réessayez quand le réseau revient."
            } catch (e: ErreurApi.AppliTropAncienne) {
                fr.scolia.mobile.app.ui.MiseAJour.exiger(e.message)
            } catch (e: ErreurApi) {
                erreur = e.message
            }
        }
    }

    /** Retour au premier plan : purge des lectures échues (DA1 : minuit passé pendant l'arrière-plan). */
    fun auPremierPlan() {
        cache.purgerEchues(System.currentTimeMillis())
        envoyerAppelsVoyageEnFond()
        verifierFichesEnFond()
        // Notifications : réinscrit l'appareil (jeton renouvelé, appareil « vu » récemment côté serveur). Au mieux.
        fr.scolia.mobile.app.push.RelaisPush.surJetonRenouvele = { actualiserPush() }
        actualiserPush()
    }

    private fun actualiserPush() {
        if (etat !is EtatConnexion.Connecte) return
        viewModelScope.launch { try { service?.actualiserPush() } catch (_: Exception) { } }
    }

    /** Écran demandé par le toucher d'une notification (`cible`), consommé par la coquille une fois connecté. */
    var cibleNotification by mutableStateOf<String?>(null)

    fun ouvrirDepuisPush(cible: String) { cibleNotification = cible }

    /** Phrases de l'interface dans la langue choisie (socle 29) ; `null` : français. Jamais gardé sur l'appareil. */
    var dictionnaire by mutableStateOf<Dictionnaire?>(null)
        private set

    /** Change quand un réglage du portail est modifié : l'accueil se relit. */
    var versionPortail by mutableIntStateOf(0)
        private set

    fun portailChange() { versionPortail++ }

    /** Portes, modules fermés, lecture seule (socle 28) ; `null` : pas encore lu, rien n'est retiré. */
    var ouverture by mutableStateOf<SessionPortail?>(null)
        private set

    /** À l'ouverture de la coquille : sans réseau, l'appli reste telle quelle et le serveur garde le dernier mot. */
    suspend fun lireOuverture() {
        val c = client ?: return
        try { ouverture = c.sessionPortail() } catch (e: CancellationException) { throw e } catch (_: Exception) { }
    }

    /** Au mieux, après l'accueil : langue, nombre du widget, ouverture comptée. Une panne ici ne se voit pas. */
    fun actualiserPortail() {
        val c = client ?: return
        viewModelScope.launch {
            try { dictionnaire = c.dictionnairePortail() } catch (e: CancellationException) { throw e } catch (_: Exception) { }
            try { WidgetAccueil.ecrire(getApplication(), c.aFaire().compteur) } catch (e: CancellationException) { throw e } catch (_: Exception) { }
            try { c.mesurerPortail("accueil") } catch (e: CancellationException) { throw e } catch (_: Exception) { }
        }
    }

    private fun oublierPortail() {
        dictionnaire = null
        ouverture = null
        WidgetAccueil.ecrire(getApplication(), null)
    }

    /** Horodatage de mise en arrière-plan (survit aux recréations de l'activité). */
    var arrierePlanDepuis: Long = 0L

    fun connexionPasskey(email: String) = action {
        prefs.dernierEmail = email.trim()
        etat = service!!.connexionPasskey(email)
        appliquerPostePartage()
        verrouille = false // connexion à l'instant : pas de second déverrouillage
    }

    fun connexionMotDePasse(email: String, mdp: String) = action {
        prefs.dernierEmail = email.trim()
        etat = service!!.connexionMotDePasse(email, mdp)
        appliquerPostePartage()
        verrouille = false
    }

    fun secondFacteur(defi: PasskeyChallenge) = action {
        etat = service!!.terminerPasskey(defi)
        appliquerPostePartage()
        verrouille = false
    }

    fun enroler(mdp: String) = action {
        service!!.enrolerPasskey(mdp, "Téléphone Android")
        etat = service!!.reprendre()
    }

    fun deconnexion() {
        val attente = gestesNonEnvoyes()
        if (attente > 0) deconnexionAConfirmer = attente else deconnecter()
    }

    fun confirmerDeconnexion() {
        deconnexionAConfirmer = null
        deconnecter()
    }

    private fun deconnecter() = action {
        effacerJournalAppel()
        oublierPortail()
        service?.deconnexion()
        etat = EtatConnexion.Deconnecte
        if (prefs.postePartage) prefs.dernierEmail = null
    }

    /** Session refusée par le serveur (révocation à distance, expiration). */
    fun sessionPerdue() {
        effacerJournalAppel(garderExamen = true)
        oublierPortail()
        service?.oublier()
        etat = EtatConnexion.Deconnecte
        erreur = "Votre session a pris fin. Reconnectez-vous."
    }

    private fun action(bloc: suspend () -> Unit) {
        viewModelScope.launch {
            occupe = true
            erreur = null
            try {
                bloc()
            } catch (e: ErreurApi.NonAuthentifie) {
                sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                fr.scolia.mobile.app.ui.MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message ?: "Erreur inattendue."
            } finally {
                occupe = false
            }
        }
    }
}

private const val CLE_JOURNAL_APPEL = "appel.hors_ligne.journal"

private const val CLE_JOURNAL_RETENUE = "retenue.hors_ligne.journal"
private const val CLE_JOURNAL_SELF = "repas.self.journal"
private const val CLE_JOURNAL_EXAMEN = "journal-emargement-examen"
private const val CLE_LISTE_SELF = "repas.self.liste"
private const val CLE_QR_REPAS = "repas.qr"
