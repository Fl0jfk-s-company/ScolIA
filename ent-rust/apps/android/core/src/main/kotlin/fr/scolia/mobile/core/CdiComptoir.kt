package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- CDI, comptoir : carte, prêt, retour, prolongation, exemplaire au scanner (socle 45, lot BIB9) ----------
// Sources : `ent-db/src/cdi_pret.rs` (`EmprunteurVue`, `PretVue`, `OuvrirPret`, `EnregistrerRetour`, `ResultatRetour`),
// `ent-db/src/cdi.rs` (`ExemplaireVue`) et `ent-api/src/cdi.rs`. Personnel qui a le droit `cdi.preter`. Le serveur décide de
// tout (maximum, retard, exemplaire réservé, catégorie) ; un refus se lit tel quel et la dérogation exige un motif (R-CDI7).
// Le jeton de la carte (secret, R-CDI9) voyage dans le corps d'un POST, jamais dans une URL, ne se garde qu'en mémoire le
// temps du passage au comptoir et n'est jamais journalisé. Aucune liste nominative de retardataires (R-CDI4). Aucune
// lecture n'est gardée ; seules les écritures d'une coupure le sont (`CdiFileComptoir.kt`). Le reste du CDI est sur le web (D-003).

/** Identité minimale au comptoir (R-CDI21) : nom, prénom, catégorie et comptes. Rien d'autre. */
@Serializable
data class EmprunteurCdi(
    @SerialName("personne_id") val personneId: String,
    val nom: String,
    val prenom: String? = null,
    val categorie: String = "",
    @SerialName("max_documents") val maxDocuments: Int = 0,
    @SerialName("en_cours") val enCours: Long = 0,
    @SerialName("en_retard") val enRetard: Long = 0,
)

/** Un prêt en cours de l'emprunteur identifié (avec le titre : comptoir seulement). */
@Serializable
data class PretComptoirCdi(
    val id: String,
    @SerialName("exemplaire_id") val exemplaireId: String = "",
    @SerialName("code_barres") val codeBarres: String = "",
    val titre: String? = null,
    @SerialName("ouvert_le") val ouvertLe: String = "",
    /** Date `AAAA-MM-JJ`. */
    val echeance: String,
    val prolongations: Int = 0,
    @SerialName("en_retard") val enRetard: Boolean = false,
)

/** `GET /cdi/exemplaires/par-code/{code}` : un exemplaire lu au scanner. */
@Serializable
data class ExemplaireCdi(
    val id: String,
    @SerialName("notice_id") val noticeId: String? = null,
    val titre: String? = null,
    @SerialName("code_barres") val codeBarres: String = "",
    val cote: String? = null,
    val localisation: String = "",
    val etat: String = "",
    /** `disponible`, `en_pret`, `reserve`, `exclu_pret`, `en_reparation`, `perdu`, `retire`. */
    val statut: String,
)

@Serializable
data class JetonCdiBody(val jeton: String)

@Serializable
data class OuvrirPretCdiBody(
    val jeton: String,
    @SerialName("code_barres") val codeBarres: String,
    @SerialName("derogation_motif") val derogationMotif: String? = null,
)

@Serializable
data class RetourCdiBody(
    @SerialName("code_barres") val codeBarres: String,
    val etat: String? = null,
)

/** Réponse d'un retour : `rendu`, ou `anomalie` (l'exemplaire n'était pas prêté : consigné, jamais bloquant). */
@Serializable
data class ResultatRetourCdi(
    val resultat: String,
    @SerialName("exemplaire_id") val exemplaireId: String = "",
    @SerialName("pret_id") val pretId: String? = null,
    @SerialName("en_retard") val enRetard: Boolean = false,
)

/** Ce que contient un code lu (caméra) ou saisi. */
sealed class CodeCdi {
    /** Jeton de la carte d'un emprunteur (64 caractères hexadécimaux). */
    class Carte(val jeton: String) : CodeCdi() {
        override fun toString() = "Carte(…)"
    }

    /** Code-barres d'un exemplaire. */
    data class Exemplaire(val code: String) : CodeCdi()
}

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object ComptoirCdi {
    const val PREFIXE_CHEMINS = "/cdi/"

    val MODULE = Module("CDI_COMPTOIR", "Comptoir du CDI", 260, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("cdi.preter") }

    private val HEX64 = Regex("^[0-9a-fA-F]{64}$")

    /** Un code lu est soit le jeton d'une carte (64 caractères hexadécimaux), soit un code-barres d'exemplaire. `null` : rien d'exploitable. */
    fun classer(lu: String): CodeCdi? {
        val t = lu.trim()
        if (t.isEmpty() || t.length > 128 || t.any { it.isISOControl() || it.isWhitespace() }) return null
        return if (HEX64.matches(t)) CodeCdi.Carte(t.lowercase()) else CodeCdi.Exemplaire(t)
    }

    /** Motif de dérogation : 3 à 300 caractères sur une ligne (règle du serveur), sinon `null` et le bouton reste inactif. */
    fun motifDerogation(saisie: String): String? {
        val t = saisie.trim()
        return t.takeIf { it.length in 3..300 && '\n' !in it && '\r' !in it }
    }

    fun nomComplet(e: EmprunteurCdi): String = listOfNotNull(e.prenom?.takeIf { it.isNotBlank() }, e.nom).joinToString(" ")

    fun libelleCategorie(c: String): String = when (c) {
        "eleve_college" -> "Élève de collège"
        "eleve_lycee" -> "Élève de lycée"
        "eleve_interne" -> "Élève interne"
        "personnel" -> "Personnel"
        "intervenant" -> "Intervenant"
        else -> c
    }

    /** « 2 documents sur 5, dont 1 en retard ». */
    fun libelleComptes(e: EmprunteurCdi): String {
        val base = "${e.enCours} document${if (e.enCours > 1) "s" else ""} sur ${e.maxDocuments}"
        return if (e.enRetard > 0) "$base, dont ${e.enRetard} en retard" else base
    }

    fun jour(iso: String): String = if (iso.length >= 10) "${iso.substring(8, 10)}/${iso.substring(5, 7)}/${iso.substring(0, 4)}" else iso

    fun libellePret(p: PretComptoirCdi): String = (p.titre?.takeIf { it.isNotBlank() } ?: "Document ${p.codeBarres}".trim()) + if (p.enRetard) " (en retard)" else ""

    fun libelleEcheance(p: PretComptoirCdi): String = "à rendre le ${jour(p.echeance)}" + if (p.prolongations > 0) " · prolongé ${p.prolongations} fois" else ""

    /** Les prêts en retard d'abord, puis par échéance. */
    fun pretsTries(l: List<PretComptoirCdi>): List<PretComptoirCdi> = l.sortedWith(compareByDescending<PretComptoirCdi> { it.enRetard }.thenBy { it.echeance })

    fun libelleStatut(s: String): String = when (s) {
        "disponible" -> "Disponible"
        "en_pret" -> "Prêté"
        "reserve" -> "Mis de côté pour une réservation"
        "exclu_pret" -> "Consultation sur place"
        "en_reparation" -> "En réparation"
        "perdu" -> "Déclaré perdu"
        "retire" -> "Sorti de l'inventaire"
        else -> s
    }

    fun libelleExemplaire(e: ExemplaireCdi): String = e.titre?.takeIf { it.isNotBlank() } ?: "Document ${e.codeBarres}".trim()

    fun libelleRetour(r: ResultatRetourCdi): String = when {
        r.resultat == "anomalie" -> "Cet exemplaire n'était pas prêté : le retour est consigné pour vérification."
        r.enRetard -> "Retour enregistré (rendu en retard)."
        else -> "Retour enregistré."
    }

    /** Un refus 409 de prêt (retard, maximum atteint) se déroge avec un motif ; les autres refus (exemplaire prêté, perdu…) non. */
    fun derogationPossible(e: Throwable): Boolean {
        if (e !is ErreurApi.Refus || e.statut != 409 || e.code == "idempotence.en_cours") return false
        val m = e.message.orEmpty()
        return m.contains("déroger") || m.contains("derogation") || m.contains("dérogation")
    }

    /** ISBN-13 (EAN 978/979, clé vérifiée) contenu dans un code lu ou saisi, sinon `null`. */
    fun isbn13(lu: String): String? {
        val t = lu.trim().replace("-", "").replace(" ", "")
        if (t.length != 13 || !t.all { it in '0'..'9' } || !(t.startsWith("978") || t.startsWith("979"))) return null
        val somme = t.withIndex().sumOf { (i, c) -> (c - '0') * if (i % 2 == 0) 1 else 3 }
        return t.takeIf { somme % 10 == 0 }
    }

    fun intentionPret(personneId: String, code: String): String = "cdi-pret:$personneId:$code"

    fun intentionRetour(code: String): String = "cdi-retour:$code"

    fun intentionProlongation(pretId: String): String = "cdi-prolonge-comptoir:$pretId"
}

// ---------- Appels ----------

suspend fun ApiClient.emprunteurCdi(jeton: String): EmprunteurCdi =
    post("/cdi/comptoir/emprunteur", json.encodeToString(JetonCdiBody.serializer(), JetonCdiBody(jeton)), EmprunteurCdi.serializer())

suspend fun ApiClient.pretsEnCoursCdi(jeton: String): List<PretComptoirCdi> =
    post("/cdi/comptoir/prets-en-cours", json.encodeToString(JetonCdiBody.serializer(), JetonCdiBody(jeton)), ListSerializer(PretComptoirCdi.serializer()))

suspend fun ApiClient.exemplaireParCodeCdi(code: String): ExemplaireCdi =
    get("/cdi/exemplaires/par-code/${ApiClient.seg(code)}", ExemplaireCdi.serializer())

suspend fun ApiClient.ouvrirPretCdi(corps: OuvrirPretCdiBody, cle: String? = null): PretComptoirCdi =
    post("/cdi/prets", json.encodeToString(OuvrirPretCdiBody.serializer(), corps), PretComptoirCdi.serializer(), cle = cle)

suspend fun ApiClient.retourCdi(codeBarres: String, cle: String? = null): ResultatRetourCdi =
    post("/cdi/retours", json.encodeToString(RetourCdiBody.serializer(), RetourCdiBody(codeBarres)), ResultatRetourCdi.serializer(), cle = cle)

suspend fun ApiClient.prolongerPretComptoirCdi(pretId: String, cle: String? = null): PretComptoirCdi =
    post("/cdi/prets/${ApiClient.seg(pretId)}/prolongation", "{}", PretComptoirCdi.serializer(), cle = cle)
