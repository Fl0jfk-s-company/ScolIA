package fr.scolia.mobile.core

import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.nullable

// ---------- Accueil et sûreté (socle 14, lot AC4a) : alerte de mise en sûreté (PPMS) ----------
// Sources : `ent-types/src/accueil.rs` (`AlerteSaisieDto`, `AlerteDto`, `PointageSaisieDto`, `PresentsAlerteDto`),
// `ent-db/src/accueil_ac4.rs`. Le serveur décide de tout (droit `accueil.alerte`, une seule alerte ouverte par établissement,
// heure de déclenchement et de levée : celle du serveur, une alerte levée ne se rouvre ni ne se supprime). Aucun nom d'élève
// dans « qui est là » : le serveur ne rend que des compteurs et des identifiants ; les noms se demandent un à un, avec les
// droits de la personne, et ne sont jamais gardés sur l'appareil.

@Serializable
data class AlerteSurete(
    val id: String,
    val kind: String,
    /** Obligatoire : un champ absent ne doit jamais se lire « alerte réelle » par défaut. */
    val exercice: Boolean,
    @SerialName("declenchee_le") val declencheeLe: String,
    @SerialName("levee_le") val leveeLe: String? = null,
)

/** `GET /accueil/alerte/presents` : compteurs et identifiants, aucun nom. */
@Serializable
data class PresentsAlerte(
    @SerialName("produite_le") val produiteLe: String,
    val alerte: AlerteSurete,
    @SerialName("eleves_en_classe") val elevesEnClasse: Int = 0,
    val internes: Int = 0,
    val visiteurs: Int = 0,
    @SerialName("en_securite") val enSecurite: Int = 0,
    @SerialName("a_chercher") val aChercher: List<String> = emptyList(),
)

@Serializable
data class DeclencherAlerteBody(val kind: String, val exercice: Boolean = false)

@Serializable
data class PointageAlerteBody(@SerialName("eleve_id") val eleveId: String, val statut: String)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur valide. */
object MiseEnSurete {
    val MODULE = Module("MISE_EN_SURETE", "Mise en sûreté", 122, "alerte")

    /** Déclencher, lever, voir les présents et pointer : `accueil.alerte`, portée établissement. */
    val DECLARATION: DeclarationModule = declarer(MODULE, 12) { c -> c.profil == Profil.PERSONNEL && c.aEtablissement(ACTION) }

    const val ACTION = "accueil.alerte"

    val KINDS = listOf("incendie", "intrusion", "confinement", "evacuation", "autre")
    val STATUTS_POINTAGE = listOf("en_securite", "manquant")

    /** Après une erreur de transport l'issue est incertaine : relire l'état avant de renvoyer (le serveur refuse une seconde alerte). */
    const val MESSAGE_COUPURE = "La connexion a échoué : l'alerte n'est peut-être pas partie. Rouvrez l'écran pour vérifier avant de renvoyer ; appelez aussi le numéro d'urgence de l'établissement."

    fun libelleKind(k: String) = when (k) {
        "incendie" -> "Incendie"
        "intrusion" -> "Intrusion"
        "confinement" -> "Confinement"
        "evacuation" -> "Évacuation"
        "autre" -> "Autre danger"
        else -> k
    }

    fun libelleStatut(s: String) = when (s) {
        "en_securite" -> "En sécurité"
        "manquant" -> "Manquant"
        else -> s
    }

    /** « Alerte réelle » ou « Exercice », jamais confondus. */
    fun nature(a: AlerteSurete): String = if (a.exercice) "Exercice" else "Alerte réelle"

    fun titre(a: AlerteSurete): String = "${nature(a)} : ${libelleKind(a.kind).lowercase()}"

    /** Texte de la confirmation avant de déclencher : la personne doit voir si c'est réel ou un exercice. */
    fun questionDeclencher(b: DeclencherAlerteBody): String =
        if (b.exercice) "Lancer un exercice « ${libelleKind(b.kind).lowercase()} » ?" else "Déclencher une alerte réelle « ${libelleKind(b.kind).lowercase()} » ?"

    fun avertissementDeclencher(b: DeclencherAlerteBody): String =
        if (b.exercice) "C'est un exercice : l'alerte est enregistrée comme tel. Sauf réglage contraire, les personnels reçoivent un avis marqué « EXERCICE ». Elle se lève ici quand il est terminé."
        else "L'alerte est enregistrée avec votre nom et l'heure. Sauf réglage contraire, les personnels sont prévenus sur ScolIA ; ni les secours ni les familles ne le sont. Déclenchez la sonnerie ou le signal de l'établissement et appelez le 17, le 18 ou le 112."

    /** Heure `HH:MM` (heure de l'appareil) ; le texte brut si illisible. */
    fun heure(iso: String, fuseau: java.time.ZoneId = java.time.ZoneId.systemDefault()): String =
        try {
            java.time.OffsetDateTime.parse(iso).atZoneSameInstant(fuseau).toLocalTime().let { "%02d:%02d".format(it.hour, it.minute) }
        } catch (e: Exception) {
            iso
        }

    /** Total à mettre en sûreté : élèves en classe, internes et visiteurs (les internes peuvent recouper les élèves en classe : le serveur décide). */
    fun total(p: PresentsAlerte): Int = p.elevesEnClasse + p.internes + p.visiteurs

    fun resume(p: PresentsAlerte): String =
        "${p.elevesEnClasse} élève${if (p.elevesEnClasse > 1) "s" else ""} en classe, ${p.internes} interne${if (p.internes > 1) "s" else ""}, " +
            "${p.visiteurs} visiteur${if (p.visiteurs > 1) "s" else ""} · ${p.enSecurite} pointé${if (p.enSecurite > 1) "s" else ""} en sécurité · " +
            "${p.aChercher.size} à chercher"

    /** Nom affiché d'un élève à chercher : le nom si la personne a le droit de le lire, sinon une référence courte. */
    fun nomOuReference(id: String, nom: String?): String = nom ?: "Élève (réf. ${id.take(8)})"

    fun intentionDeclencher(b: DeclencherAlerteBody): String = "alerte:${b.kind}:${b.exercice}"
    fun intentionLever(id: String): String = "alerte-lever:$id"
    fun intentionPointer(b: PointageAlerteBody): String = "alerte-pointage:${b.eleveId}:${b.statut}"

    /** Familles d'intentions : un succès oublie les clés sœurs gardées après un échec incertain (sinon une réponse périmée serait rejouée). */
    const val FAMILLE_DECLENCHER = "alerte:"
    fun famillePointer(b: PointageAlerteBody): String = "alerte-pointage:${b.eleveId}:"

    /** Mention sous la liste : une liste vide ne prouve rien si l'appel du jour n'est pas fait. */
    fun messageListeVide(p: PresentsAlerte): String =
        if (p.elevesEnClasse + p.internes > 0) "Personne à chercher : tous les élèves comptés sont pointés. Les élèves sans appel du jour ne figurent pas ici."
        else "Aucun élève compté : l'appel du jour n'est peut-être pas fait. Cette liste ne remplace pas le pointage sur place."

    /** « Alerte réelle : incendie » : phrase après un déclenchement réussi. */
    fun infoDeclenchee(a: AlerteSurete): String = "${titre(a)}, déclenchée à ${heure(a.declencheeLe)}."
}

// ---------- Appels (lecture directe : aucune copie hors ligne, aucun cache) ----------

/** `GET /accueil/alerte` : l'alerte ouverte, ou `null`. */
suspend fun ApiClient.alerteOuverte(): AlerteSurete? =
    get("/accueil/alerte", AlerteSurete.serializer().nullable)

suspend fun ApiClient.declencherAlerte(corps: DeclencherAlerteBody, cle: String? = null): AlerteSurete =
    post("/accueil/alerte", json.encodeToString(DeclencherAlerteBody.serializer(), corps), AlerteSurete.serializer(), cle = cle)

suspend fun ApiClient.leverAlerte(id: String, cle: String? = null): AlerteSurete =
    post("/accueil/alerte/${ApiClient.seg(id)}/lever", "{}", AlerteSurete.serializer(), cle = cle)

/** Facultatif, après le déclenchement : l'auteur confirme que c'est bien lui. */
suspend fun ApiClient.confirmerAlerte(id: String, preuve: String) {
    postSansReponse("/accueil/alerte/${ApiClient.seg(id)}/confirmer", json.encodeToString(ConfirmationAlerteCorps.serializer(), ConfirmationAlerteCorps(preuve)))
}

suspend fun ApiClient.presentsAlerte(): PresentsAlerte =
    get("/accueil/alerte/presents", PresentsAlerte.serializer())

/** 201 sans corps. */
suspend fun ApiClient.pointerAlerte(corps: PointageAlerteBody, cle: String? = null) {
    postSansReponse("/accueil/alerte/pointages", json.encodeToString(PointageAlerteBody.serializer(), corps), cle)
}

// ---------- Signal d'un témoin (socle 14, AS10) ----------

@Serializable
data class SignalerDangerBody(val kind: String, val lieu: String)

/** Tout personnel signale un danger ; la direction est prévenue par le serveur. */
object SignalerDanger {
    val MODULE = Module("SIGNALER_DANGER", "Signaler un danger", 219, "alerte")
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL }

    const val LIEU_MAX = 120

    fun envoyable(b: SignalerDangerBody): Boolean = b.lieu.trim().isNotEmpty() && b.lieu.trim().length <= LIEU_MAX

    fun intention(b: SignalerDangerBody): String = "danger:${b.kind}:${b.lieu.trim()}"

    const val MESSAGE_ENVOYE = "Signal envoyé à la direction."
    const val MESSAGE_COUPURE = "La connexion a échoué : le signal n'est peut-être pas parti. Prévenez la direction de vive voix et, en cas de danger, appelez le 17, le 18 ou le 112."
}

/** 201 sans corps. */
suspend fun ApiClient.signalerDanger(corps: SignalerDangerBody, cle: String? = null) {
    postSansReponse("/accueil/alerte/signalements", json.encodeToString(SignalerDangerBody.serializer(), corps), cle)
}

// ---------- Consignes PPMS (socle 14, AS9) ----------

@Serializable
data class ConsignePpms(val id: String, val rubrique: String, val titre: String, val contenu: String)

/** Le serveur filtre ce que chacun a le droit de lire. */
suspend fun ApiClient.consignesPpms(): List<ConsignePpms> = get("/accueil/ppms", ListSerializer(ConsignePpms.serializer()))

/** Consignes gardées sur l'appareil pour les lire sans réseau. Jamais « évacuation » : elle peut désigner des élèves. */
object ConsignesHorsLigne {
    fun aGarder(l: List<ConsignePpms>): String = Json.encodeToString(ListSerializer(ConsignePpms.serializer()), l.filter { it.rubrique != "evacuation" })

    fun relire(texte: String?): List<ConsignePpms> = try {
        if (texte == null) emptyList() else Json { ignoreUnknownKeys = true }.decodeFromString(ListSerializer(ConsignePpms.serializer()), texte)
    } catch (e: Exception) {
        emptyList()
    }
}
