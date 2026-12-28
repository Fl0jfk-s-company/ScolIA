package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Accueil (socle 14, lot AC8) : l'appel d'un parent devient une déclaration d'absence ----------
// Mécanisme existant du lot 131 (`POST /vs/declarations/accueil`, `ent-types/src/vie_scolaire.rs`) : aucun second modèle
// d'absence. Le serveur décide de tout (droit `absences.declarer`, motif connu, période, doublon, rapprochement avec l'appel).
// Lecture directe, rien n'est gardé sur l'appareil.

@Serializable
data class MotifAccueil(val code: String, val libelle: String)

/** Ce que l'accueil sait de l'élève à l'instant, sans motif (lecture journalisée par le serveur). */
@Serializable
data class SituationAccueil(
    @SerialName("en_sortie") val enSortie: Boolean = false,
    val prevenu: Boolean = false,
    @SerialName("absent_ce_matin") val absentCeMatin: Boolean = false,
    @SerialName("acces_interdit") val accesInterdit: Boolean = false,
)

@Serializable
data class DeclarationAccueilBody(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("debut_jour") val debutJour: String,
    @SerialName("debut_heure") val debutHeure: String? = null,
    @SerialName("fin_jour") val finJour: String,
    @SerialName("fin_heure") val finHeure: String? = null,
    val motif: String,
    val commentaire: String? = null,
    @SerialName("declarant_nom") val declarantNom: String,
    @SerialName("declarant_qualite") val declarantQualite: String? = null,
)

@Serializable
data class DeclarationEnregistree(val id: String)

/** Logique d'écran pure (testée hors Android). */
object AppelParent {
    val MODULE = Module("APPEL_PARENT", "Appel d'un parent", 128, "personne")

    const val ACTION = "absences.declarer"
    const val COMMENTAIRE_MAX = 1000

    val DECLARATION: DeclarationModule = declarer(MODULE, 13) { c -> c.profil == Profil.PERSONNEL && c.aEtablissement(ACTION) }

    const val MESSAGE_COUPURE = "La connexion a échoué : l'absence n'est peut-être pas enregistrée. Renvoyez-la sans rien modifier (elle ne sera pas enregistrée deux fois)."

    /** Le motif système « appel » n'est jamais proposé. */
    fun motifsProposes(l: List<MotifAccueil>) = l.filter { it.code != "appel" }

    private val JOUR = Regex("""\d{4}-\d{2}-\d{2}""")
    private val HEURE = Regex("""([01]\d|2[0-3]):[0-5]\d""")

    private fun optionnel(t: String) = t.trim().ifEmpty { null }

    /** Message d'erreur de la saisie ; `null` si elle peut partir. Dates `AAAA-MM-JJ`, heures `HH:MM`. */
    fun erreur(debutJour: String, finJour: String, debutHeure: String, finHeure: String, motif: String, nom: String, commentaire: String): String? {
        val d = debutJour.trim()
        val f = finJour.trim().ifEmpty { d }
        val dh = debutHeure.trim()
        val fh = finHeure.trim()
        return when {
            nom.isBlank() -> "Indiquez le nom de la personne qui a prévenu."
            motif.isBlank() -> "Choisissez un motif."
            !JOUR.matches(d) || !JOUR.matches(f) -> "Date invalide (AAAA-MM-JJ)."
            f < d -> "Le dernier jour ne peut pas précéder le premier."
            (dh.isNotEmpty() && !HEURE.matches(dh)) || (fh.isNotEmpty() && !HEURE.matches(fh)) -> "Heure invalide (HH:MM)."
            f == d && dh.isNotEmpty() && fh.isNotEmpty() && fh <= dh -> "L'heure de fin doit suivre l'heure de début."
            commentaire.length > COMMENTAIRE_MAX -> "Le commentaire est limité à $COMMENTAIRE_MAX caractères."
            else -> null
        }
    }

    fun corps(eleveId: String, debutJour: String, finJour: String, debutHeure: String, finHeure: String, motif: String, nom: String, qualite: String, commentaire: String): DeclarationAccueilBody? {
        if (erreur(debutJour, finJour, debutHeure, finHeure, motif, nom, commentaire) != null) return null
        val d = debutJour.trim()
        return DeclarationAccueilBody(
            eleveId, d, optionnel(debutHeure)?.let { "$it:00" }, finJour.trim().ifEmpty { d }, optionnel(finHeure)?.let { "$it:00" },
            motif, optionnel(commentaire), nom.trim(), optionnel(qualite),
        )
    }

    fun intention(b: DeclarationAccueilBody): String = "appel-parent:${b.eleveId}:${b.debutJour}:${b.debutHeure}:${b.finJour}:${b.finHeure}:${b.motif}"

    /** États lisibles, sans motif. */
    fun etats(s: SituationAccueil): List<String> = buildList {
        if (s.accesInterdit) add("Accès à l'établissement interdit aujourd'hui")
        if (s.enSortie) add("En sortie : il est attendu ailleurs aujourd'hui")
        if (s.prevenu) add("Déjà prévenu : une absence ou un retard a été annoncé")
        if (s.absentCeMatin) add("Absent ce matin à l'appel")
    }
}

// ---------- Appels ----------

suspend fun ApiClient.motifsAccueil(): List<MotifAccueil> = get("/motifs-absence", ListSerializer(MotifAccueil.serializer()))

suspend fun ApiClient.situationAccueil(eleveId: String): SituationAccueil =
    get("/assiduite/eleves/${ApiClient.seg(eleveId)}/situation-accueil", SituationAccueil.serializer())

suspend fun ApiClient.declarerAbsenceAccueil(corps: DeclarationAccueilBody, cle: String? = null): DeclarationEnregistree =
    post("/vs/declarations/accueil", json.encodeToString(DeclarationAccueilBody.serializer(), corps), DeclarationEnregistree.serializer(), cle = cle)
