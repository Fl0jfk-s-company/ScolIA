package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Bulletins scolaires de l'enfant, côté famille (socle 23, lot B12 « mes bulletins ») ----------
// Sources : `ent-types/src/evaluations.rs` (`BulletinDto`, `BulletinDetailDto`, `BulletinContenuDto`), routes
// `GET /evaluations/eleves/{id}/bulletins` et `GET /evaluations/bulletins/{id}` : la famille ne reçoit que les
// versions **publiées** (le serveur juge le lien parent-enfant et le droit de recevoir les bulletins). **Lecture
// seule** : rien n'est recalculé, aucun cache hors ligne (données d'élève). Le PDF est rendu dans l'appli ; la demande
// d'explication (BUL-260) passe par `POST /evaluations/bulletins/{id}/demandes` (la réponse du personnel est lue ici).

@Serializable
data class BulletinEleve(
    val id: String,
    @SerialName("periode_id") val periodeId: String = "",
    val version: Int = 1,
    val statut: String = "publie",
    @SerialName("publie_le") val publieLe: String? = null,
    val motif: String? = null,
)

@Serializable
data class LigneBulletin(
    val matiere: String,
    val coef: Double = 1.0,
    val moyenne: Double? = null,
    @SerialName("moyenne_classe") val moyenneClasse: Double? = null,
    val appreciation: String? = null,
)

@Serializable
data class ConseilBulletin(
    val appreciation: String = "",
    val mention: String? = null,
    @SerialName("avis_orientation") val avisOrientation: String? = null,
)

@Serializable
data class ContenuBulletin(
    @SerialName("eleve_prenom") val elevePrenom: String = "",
    @SerialName("eleve_nom") val eleveNom: String = "",
    val classe: String = "",
    @SerialName("periode_libelle") val periodeLibelle: String = "",
    val lignes: List<LigneBulletin> = emptyList(),
    @SerialName("moyenne_generale") val moyenneGenerale: Double? = null,
    @SerialName("moyenne_generale_classe") val moyenneGeneraleClasse: Double? = null,
    @SerialName("appreciation_generale") val appreciationGenerale: String? = null,
    val conseil: ConseilBulletin? = null,
    val absences: Long = 0,
    @SerialName("absences_non_justifiees") val absencesNonJustifiees: Long = 0,
    val retards: Long = 0,
    val version: Int = 1,
)

@Serializable
data class DetailBulletin(val bulletin: BulletinEleve, val contenu: ContenuBulletin)

@Serializable
data class DemandeExplication(
    val id: String,
    @SerialName("bulletin_id") val bulletinId: String = "",
    val cible: String = "autre",
    val matiere: String? = null,
    val message: String = "",
    val etat: String = "ouverte",
    val reponse: String? = null,
    @SerialName("cree_le") val creeLe: String? = null,
)

@Serializable
data class SaisieDemandeExplication(val cible: String, val matiere: String? = null, val message: String)

/** Logique d'écran pure (testée hors Android). Le serveur décide de tout ; l'appli n'affiche que le bulletin figé. */
object BulletinsScolaires {
    const val PREFIXE_CHEMINS = "/evaluations/"

    const val LONGUEUR_MESSAGE = 1000
    const val LONGUEUR_MATIERE = 120

    /** Les objets d'une demande (mêmes valeurs que le serveur). */
    val CIBLES = listOf(
        "appreciation" to "Une appréciation",
        "mention" to "La mention",
        "moyenne" to "Une moyenne",
        "autre" to "Autre chose",
    )

    fun libelleCible(c: String): String = CIBLES.firstOrNull { it.first == c }?.second ?: "Autre chose"

    /** Corps à envoyer, ou `null` si le message est vide ou trop long (le serveur juge de toute façon). */
    fun composer(cible: String, matiere: String, message: String): SaisieDemandeExplication? {
        val m = message.trim()
        if (m.isEmpty() || m.length > LONGUEUR_MESSAGE) return null
        val k = if (CIBLES.any { it.first == cible }) cible else "autre"
        return SaisieDemandeExplication(k, matiere.trim().take(LONGUEUR_MATIERE).ifEmpty { null }, m)
    }

    /** Ligne d'état d'une demande : en attente, ou réponse du personnel. */
    fun etat(d: DemandeExplication): String = if (d.etat == "repondue") "Réponse reçue" else "En attente de réponse"

    fun intitule(d: DemandeExplication): String =
        libelleCible(d.cible) + (d.matiere?.takeIf { it.isNotBlank() }?.let { " · $it" } ?: "")

    const val MENTION_SANTE = "Ne donnez pas d'information de santé dans ce message."

    const val MESSAGE_PDF_ILLISIBLE = "Le bulletin n'a pas pu être affiché."

    /** Le bulletin en PDF (copie figée de la version publiée), téléchargé en octets par `bulletinPdf`. */
    fun pdf(id: String) = "/evaluations/bulletins/${ApiClient.seg(id)}/pdf"

    /** `12,5` ; `—` sans note (un chiffre n'est jamais inventé). */
    fun note(n: Double?): String = if (n == null) "—" else "%.2f".format(java.util.Locale.FRANCE, n).trimEnd('0').trimEnd(',')

    /** Les plus récents d'abord (date de publication), puis version décroissante ; ordre stable. */
    fun ordonner(l: List<BulletinEleve>): List<BulletinEleve> =
        l.sortedWith(compareByDescending<BulletinEleve> { it.publieLe ?: "" }.thenByDescending { it.version }.thenBy { it.id })

    /** Titre : « Bulletin du 1er trimestre » n'est pas connu sans le contenu : on montre la version et la date. */
    fun titre(b: BulletinEleve): String = "Bulletin" + if (b.version > 1) " (version ${b.version})" else ""

    fun detail(b: BulletinEleve): String =
        b.publieLe?.take(10)?.split('-')?.takeIf { it.size == 3 }?.let { "Publié le ${it[2]}/${it[1]}/${it[0]}" } ?: "Publié"

    fun ligne(l: LigneBulletin): String = buildString {
        append(note(l.moyenne))
        if (l.moyenneClasse != null) append(" · classe ${note(l.moyenneClasse)}")
        append(" · coef. ${note(l.coef)}")
    }

    /** Lignes de synthèse : moyenne générale, assiduité, avis du conseil. Les parties absentes sont omises. */
    fun synthese(c: ContenuBulletin): List<String> = buildList {
        add("Moyenne générale : ${note(c.moyenneGenerale)}" + (c.moyenneGeneraleClasse?.let { " (classe ${note(it)})" } ?: ""))
        add("Absences : ${c.absences} dont ${c.absencesNonJustifiees} non justifiées · retards : ${c.retards}")
        c.appreciationGenerale?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Appréciation générale : $it") }
        c.conseil?.let { k ->
            k.mention?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Mention : $it") }
            k.appreciation.trim().takeIf { it.isNotEmpty() }?.let { add("Conseil de classe : $it") }
            k.avisOrientation?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Avis d'orientation : $it") }
        }
    }
}

// ---------- Appels ----------

/** `GET /evaluations/eleves/{id}/bulletins` : versions publiées pour la famille. */
suspend fun ApiClient.bulletinsEleve(eleveId: String): List<BulletinEleve> =
    get("/evaluations/eleves/${ApiClient.seg(eleveId)}/bulletins", ListSerializer(BulletinEleve.serializer()))

/** `GET /evaluations/bulletins/{id}` : le bulletin figé ; « introuvable » hors lien parent-enfant. */
suspend fun ApiClient.detailBulletin(id: String): DetailBulletin =
    get("/evaluations/bulletins/${ApiClient.seg(id)}", DetailBulletin.serializer())

/** `GET /evaluations/bulletins/{id}/pdf` : octets du PDF, en mémoire seulement ; le serveur juge le droit (404 neutre sinon). */
suspend fun ApiClient.bulletinPdf(id: String): ByteArray = getOctets(BulletinsScolaires.pdf(id))

/** `GET /evaluations/bulletins/{id}/demandes` : mes demandes d'explication sur ce bulletin, et les réponses. */
suspend fun ApiClient.demandesBulletin(id: String): List<DemandeExplication> =
    get("/evaluations/bulletins/${ApiClient.seg(id)}/demandes", ListSerializer(DemandeExplication.serializer()))

/** `POST /evaluations/bulletins/{id}/demandes` : pose une demande (clé d'idempotence rejouée en cas de doute). */
suspend fun ApiClient.demanderExplication(id: String, corps: SaisieDemandeExplication, cle: String? = null): DemandeExplication =
    post(
        "/evaluations/bulletins/${ApiClient.seg(id)}/demandes",
        json.encodeToString(SaisieDemandeExplication.serializer(), corps),
        DemandeExplication.serializer(),
        cle = cle,
    )

// ---------- Module (registre) ----------

/** Bulletins scolaires (socle 23) : bulletins publiés des enfants ; lecture, pour les familles et les élèves. */
val MODULE_BULLETINS = Module("BULLETINS", "Bulletins", 206, "valide")

val DECLARATION_BULLETINS = declarer(MODULE_BULLETINS) { it.profil == Profil.FAMILLE || it.profil == Profil.ELEVE }
