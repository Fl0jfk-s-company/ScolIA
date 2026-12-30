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

/** Une période validée du livret du premier degré : des libellés, rien d'autre. */
@Serializable
data class LivretFamille(
    val annee: String,
    val periode: String,
    @SerialName("vise_le") val viseLe: String,
    val domaines: List<LigneLivretFamille> = emptyList(),
    val appreciation: String? = null,
)

@Serializable
data class LigneLivretFamille(val domaine: String, val maitrise: String)

@Serializable
data class LigneBulletin(
    val matiere: String,
    val coef: Double = 1.0,
    val moyenne: Double? = null,
    @SerialName("moyenne_classe") val moyenneClasse: Double? = null,
    val appreciation: String? = null,
    val professeur: String? = null,
    val evolution: Double? = null,
    val elements: List<String> = emptyList(),
    val synthese: String? = null,
)

@Serializable
data class ProjetBulletin(val genre: String = "", val intitule: String = "")

@Serializable
data class StageBulletin(val du: String = "", val au: String = "", val lieu: String = "")

@Serializable
data class BilanCycleBulletin(val cycle: String = "", val domaines: List<List<String>> = emptyList())

/** Rubriques hors notes, figées avec le bulletin ; une liste vide ne s'affiche pas. */
@Serializable
data class RubriquesBulletin(
    val projets: List<ProjetBulletin> = emptyList(),
    val stages: List<StageBulletin> = emptyList(),
    val attestations: List<String> = emptyList(),
    val accompagnements: List<String> = emptyList(),
    @SerialName("bilan_cycle") val bilanCycle: BilanCycleBulletin? = null,
)

/** Ce que l'établissement a choisi d'afficher, figé avec le bulletin ; absent des bulletins antérieurs. */
@Serializable
data class PresentationBulletin(
    @SerialName("sans_note") val sansNote: Boolean = false,
    val coefficients: Boolean = true,
    @SerialName("moyenne_generale") val moyenneGenerale: Boolean = true,
    val absences: Boolean = true,
    val retards: Boolean = true,
    val rang: Int? = null,
    @SerialName("effectif_classe") val effectifClasse: Int? = null,
    @SerialName("evolution_generale") val evolutionGenerale: Double? = null,
    @SerialName("professeur_principal") val professeurPrincipal: String? = null,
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
    val presentation: PresentationBulletin? = null,
    val rubriques: RubriquesBulletin = RubriquesBulletin(),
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

    /** `+0,5`, `−1,2`, `=` : écart avec la période précédente. */
    fun ecart(x: Double): String = if (x > 0) "+${note(x)}" else if (x < 0) "−${note(-x)}" else "="

    fun matiere(l: LigneBulletin): String = l.matiere + (l.professeur?.let { " ($it)" } ?: "")

    fun ligne(l: LigneBulletin, p: PresentationBulletin? = null): String = buildList {
        if (p?.sansNote != true) add(note(l.moyenne) + (l.evolution?.let { " (${ecart(it)})" } ?: ""))
        if (l.moyenneClasse != null) add("classe ${note(l.moyenneClasse)}")
        if (p?.coefficients != false && p?.sansNote != true) add("coef. ${note(l.coef)}")
    }.joinToString(" · ")

    /** `2026-11-09` en `09/11/2026`. */
    fun jour(d: String): String = d.split('-').takeIf { it.size == 3 }?.let { "${it[2]}/${it[1]}/${it[0]}" } ?: d

    /** Éléments travaillés puis synthèse de compétences ; `null` quand la ligne n'a ni l'un ni l'autre. */
    fun travaille(l: LigneBulletin): String? = listOfNotNull(
        l.elements.takeIf { it.isNotEmpty() }?.let { "Travaillé : ${it.joinToString(" ; ")}" },
        l.synthese?.let { "Compétences : $it" },
    ).joinToString("\n").ifEmpty { null }

    fun rubriques(r: RubriquesBulletin): List<String> = buildList {
        r.projets.forEach { add("${it.genre} : ${it.intitule}") }
        r.stages.forEach { add("Stage du ${jour(it.du)} au ${jour(it.au)} : ${it.lieu}") }
        r.bilanCycle?.let { b ->
            add("Bilan de fin de ${b.cycle}")
            b.domaines.filter { it.size == 2 }.forEach { add("${it[0]} : ${it[1]}") }
        }
        r.attestations.forEach { add("Attestation : $it") }
        if (r.accompagnements.isNotEmpty()) add("Accompagnements : ${r.accompagnements.joinToString(" · ")}")
    }

    /** Lignes de synthèse : moyenne générale, assiduité, avis du conseil. Ce qui n'est pas affiché n'apparaît pas. */
    fun synthese(c: ContenuBulletin): List<String> = buildList {
        val p = c.presentation
        if (p?.moyenneGenerale != false) {
            add(
                "Moyenne générale : ${note(c.moyenneGenerale)}" + (p?.evolutionGenerale?.let { " (${ecart(it)})" } ?: "") +
                    (c.moyenneGeneraleClasse?.let { " (classe ${note(it)})" } ?: ""),
            )
        }
        if (p?.rang != null && p.effectifClasse != null) add("Rang : ${p.rang} sur ${p.effectifClasse}")
        val vie = buildList {
            if (p?.absences != false) add("${if (p != null) "Demi-journées d'absence" else "Absences"} : ${c.absences} dont ${c.absencesNonJustifiees} non justifiées")
            if (p?.retards != false) add("retards : ${c.retards}")
        }
        if (vie.isNotEmpty()) add(vie.joinToString(" · ").replaceFirstChar { it.uppercase() })
        p?.professeurPrincipal?.let { add("Professeur principal : $it") }
        c.appreciationGenerale?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Appréciation générale : $it") }
        c.conseil?.let { k ->
            k.mention?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Mention : $it") }
            k.appreciation.trim().takeIf { it.isNotEmpty() }?.let { add("Conseil de classe : $it") }
            k.avisOrientation?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Avis d'orientation : $it") }
        }
        addAll(rubriques(c.rubriques))
    }
}

// ---------- Appels ----------

/** `GET /evaluations/eleves/{id}/bulletins` : versions publiées pour la famille. */
suspend fun ApiClient.bulletinsEleve(eleveId: String): List<BulletinEleve> =
    get("/evaluations/eleves/${ApiClient.seg(eleveId)}/bulletins", ListSerializer(BulletinEleve.serializer()))

/** `GET /ecoles/famille/livret/{eleve}` : périodes validées du livret (vide au second degré). */
suspend fun ApiClient.livretFamille(eleveId: String): List<LivretFamille> =
    get("/ecoles/famille/livret/${ApiClient.seg(eleveId)}", ListSerializer(LivretFamille.serializer()))

/** `GET /ecoles/famille/livret/{eleve}/pdf` : les périodes validées en un document. */
suspend fun ApiClient.livretFamillePdf(eleveId: String): ByteArray = getOctets("/ecoles/famille/livret/${ApiClient.seg(eleveId)}/pdf")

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
