package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Positionner les compétences, côté personnel (socle 22, lot C10, avec C7 : échelles CECRL/LSL et motif interne) ----------
// La lecture par la famille et l'élève est dans `CompetencesFamille.kt` ; ce fichier ne sert que le personnel qui évalue.
// Sources : `ent-types/src/competences.rs` et `competences_suivi.rs`. Même règle que le web : le serveur décide de tout
// (droit, période, échelle, version en vigueur) ; ces écrans mettent en forme et contrôlent la saisie avec les mêmes listes
// fermées. Les positionnements d'un élève sont des données scolaires : jamais de cache hors ligne (préfixe `/competences/`),
// jamais dans les journaux. Le motif interne d'un « non évaluable » n'est rendu par le serveur qu'au personnel, et l'appli
// ne l'affiche jamais ailleurs que dans cette vue du personnel.

@Serializable
data class NiveauEchelle(
    val rang: Int,
    val code: String,
    val libelle: String,
)

@Serializable
data class EchelleCompetence(
    val code: String,
    val libelle: String,
    val niveaux: List<NiveauEchelle> = emptyList(),
)

/** `GET /competences/national` : seules les échelles servent ici (l'appli ne lit pas les composantes). */
@Serializable
data class ReferentielNational(val echelles: List<EchelleCompetence> = emptyList())

@Serializable
data class VersionReferentiel(val id: String, val numero: Int, val etat: String)

@Serializable
data class ReferentielCompetence(
    val id: String,
    val code: String,
    val libelle: String,
    val versions: List<VersionReferentiel> = emptyList(),
)

@Serializable
data class ElementCompetence(
    val id: String,
    val nature: String,
    val code: String,
    @SerialName("libelle_officiel") val libelleOfficiel: String,
    @SerialName("retire_le") val retireLe: String? = null,
    val ordre: Int = 0,
)

@Serializable
data class VersionDetail(
    val version: VersionReferentiel,
    val elements: List<ElementCompetence> = emptyList(),
)

/** `GET /competences/elements/{id}/echelle` : `echelle` absente : l'élément suit l'échelle de l'année de l'élève. */
@Serializable
data class EchelleElement(
    @SerialName("element_id") val elementId: String,
    val echelle: String? = null,
)

@Serializable
data class Positionnement(
    val id: String,
    @SerialName("element_id") val elementId: String,
    @SerialName("element_code") val elementCode: String,
    @SerialName("element_libelle") val elementLibelle: String,
    val composante: String? = null,
    val date: String,
    val statut: String,
    @SerialName("niveau_code") val niveauCode: String? = null,
    @SerialName("niveau_libelle") val niveauLibelle: String? = null,
    @SerialName("echelle_code") val echelleCode: String? = null,
    /** Personnel seulement (CC-17) : le serveur ne le rend ni à la famille ni à l'élève. */
    @SerialName("motif_non_evaluable") val motifNonEvaluable: String? = null,
    val version: Int = 1,
    @SerialName("annule_le") val annuleLe: String? = null,
    @SerialName("element_retire") val elementRetire: Boolean = false,
)

@Serializable
data class PositionnerBody(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("element_id") val elementId: String,
    val date: String? = null,
    val statut: String,
    val niveau: String? = null,
    val motif: String? = null,
)

@Serializable
data class AnnulerPositionnementBody(val motif: String)

/** `GET /competences/cours` : les cours sur lesquels on saisit (saisie rapide, CMP-120). */
@Serializable
data class CoursCompetences(
    val id: String,
    val libelle: String,
    @SerialName("cible_code") val cibleCode: String = "",
)

@Serializable
data class EleveCours(@SerialName("eleve_id") val eleveId: String, val nom: String, val prenom: String)

/** Saisie contrôlée, prête à partir ; ou l'erreur par champ. */
data class SaisiePositionnement(val corps: PositionnerBody?, val erreurs: Map<String, String>)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur valide. */
object CompetencesPersonnel {
    const val PREFIXE_CHEMINS = "/competences/"
    const val ACTION_EVALUER = "competences.evaluer"

    const val STATUT_POSITIONNE = "positionne"
    const val STATUT_NON_EVALUABLE = "non_evaluable"

    /** « Absent » et « dispensé » viennent de l'évaluation (R-C5) : ils ne se saisissent pas. */
    val STATUTS_SAISIE = listOf("positionne", "non_evalue", "non_evaluable")
    val MOTIFS_NON_EVALUABLE = listOf("allophone_premiere_annee", "adaptation_dispositif", "autre")
    val MOTIFS_ANNULATION = listOf("erreur_saisie", "mauvais_eleve", "mauvais_element", "autre")

    /** Message après une erreur de transport : l'issue est incertaine, renvoyer rejoue la même clé (sans doublon). */
    const val MESSAGE_COUPURE = "La connexion a échoué : le positionnement n'est peut-être pas parti. Renvoyez-le sans rien modifier (il ne sera pas enregistré deux fois)."

    fun libelleStatut(s: String): String = when (s) {
        "positionne" -> "Positionné"
        "non_evalue" -> "Non évalué"
        "non_evaluable" -> "Non évaluable"
        "absent" -> "Absent"
        "dispense" -> "Dispensé"
        else -> s
    }

    fun libelleMotifNonEvaluable(m: String): String = when (m) {
        "allophone_premiere_annee" -> "Élève allophone, première année en France"
        "adaptation_dispositif" -> "Adaptation liée à un dispositif"
        "autre" -> "Autre motif"
        else -> m
    }

    fun libelleMotifAnnulation(m: String): String = when (m) {
        "erreur_saisie" -> "Erreur de saisie"
        "mauvais_eleve" -> "Mauvais élève"
        "mauvais_element" -> "Mauvais élément"
        "autre" -> "Autre motif"
        else -> m
    }

    fun libelleEchelle(code: String?): String = when (code) {
        null -> "Échelle de l'année"
        "cecrl" -> "CECRL (langues vivantes)"
        "lsl" -> "Livret scolaire du lycée"
        "acquis" -> "Acquis du référentiel de diplôme"
        else -> code
    }

    /** Version en vigueur d'un référentiel : la seule qu'on positionne. */
    fun versionEnVigueur(r: ReferentielCompetence): VersionReferentiel? = r.versions.firstOrNull { it.etat == "publiee" }

    /** Éléments qu'on peut positionner : version publiée, élément non retiré, jamais un simple bloc. Triés par ordre puis code. */
    fun elementsPositionnables(v: VersionDetail): List<ElementCompetence> =
        if (v.version.etat != "publiee") emptyList()
        else v.elements.filter { it.retireLe == null && it.nature != "bloc" }.sortedWith(compareBy({ it.ordre }, { it.code }))

    /** Échelle à utiliser pour l'élément : celle qu'il impose, sinon `null` (l'élève est positionné sur l'échelle de son niveau). */
    fun echelleImposee(echelles: List<EchelleCompetence>, propre: String?): EchelleCompetence? =
        propre?.let { code -> echelles.firstOrNull { it.code == code } }

    fun niveauxTries(e: EchelleCompetence): List<NiveauEchelle> = e.niveaux.sortedBy { it.rang }

    /** Phrase d'aide sous le choix du niveau : dit d'où vient l'échelle. */
    fun aideEchelle(imposee: EchelleCompetence?): String =
        if (imposee != null) "Cet élément se positionne sur l'échelle « ${imposee.libelle} » : le référentiel l'impose."
        else "Cet élément suit l'échelle de l'année du niveau de l'élève ; le serveur refuse un niveau d'une autre échelle."

    /**
     * Contrôle local avant l'envoi (mêmes règles que le serveur, qui revérifie tout) : un élément, un statut de la liste
     * fermée, un niveau si et seulement si « positionné », un motif interne si et seulement si « non évaluable » (CC-17).
     */
    fun verifier(
        eleveId: String,
        elementId: String?,
        statut: String,
        niveau: String?,
        motif: String?,
        aujourdhui: String,
        date: String? = null,
    ): SaisiePositionnement {
        val e = linkedMapOf<String, String>()
        if (elementId.isNullOrBlank()) e["element"] = "Choisissez l'élément à positionner."
        if (statut !in STATUTS_SAISIE) e["statut"] = "Choisissez un statut de la liste."
        val n = niveau?.trim().orEmpty()
        if (statut == STATUT_POSITIONNE && n.isEmpty()) e["niveau"] = "Choisissez un niveau : un élève positionné a toujours un niveau."
        if (statut != STATUT_POSITIONNE && n.isNotEmpty()) e["niveau"] = "Un statut « non évalué » ou « non évaluable » n'a pas de niveau."
        val m = motif?.trim().orEmpty()
        if (statut == STATUT_NON_EVALUABLE) {
            if (m !in MOTIFS_NON_EVALUABLE) e["motif"] = "Choisissez le motif : il reste interne à l'équipe."
        } else if (m.isNotEmpty()) {
            e["motif"] = "Seul un « non évaluable » a un motif."
        }
        val d = date?.trim().orEmpty()
        // Les dates ISO se comparent comme du texte ; format attendu AAAA-MM-JJ.
        if (d.isNotEmpty()) {
            if (!Regex("""\d{4}-\d{2}-\d{2}""").matches(d)) e["date"] = "Date invalide."
            else if (d > aujourdhui) e["date"] = "Un positionnement n'est pas daté dans le futur."
        }
        if (e.isNotEmpty()) return SaisiePositionnement(null, e)
        return SaisiePositionnement(
            PositionnerBody(eleveId, elementId!!.trim(), d.ifEmpty { null }, statut, n.ifEmpty { null }, if (statut == STATUT_NON_EVALUABLE) m else null),
            emptyMap(),
        )
    }

    /** Intention d'écriture (clé d'idempotence) : la même saisie rejouée garde la même clé tant que l'issue est incertaine. */
    fun intention(c: PositionnerBody): String =
        "positionner:${c.eleveId}:${c.elementId}:${c.date.orEmpty()}:${c.statut}:${c.niveau.orEmpty()}:${c.motif.orEmpty()}"

    fun intentionAnnulation(id: String, motif: String): String = "annuler-positionnement:$id:$motif"

    fun estActif(p: Positionnement): Boolean = p.annuleLe == null

    /** Personnel : les actifs d'abord (du plus récent au plus ancien), les annulés ensuite ; rien n'est caché. */
    fun classer(l: List<Positionnement>): List<Positionnement> =
        l.sortedWith(compareBy<Positionnement> { !estActif(it) }.thenByDescending { it.date }.thenBy { it.elementCode })

    private fun niveauLisible(p: Positionnement): String? = p.niveauLibelle ?: p.niveauCode

    /** Phrase du personnel (lue par TalkBack) : le motif interne y figure, c'est une vue réservée à l'équipe. */
    fun phrasePersonnel(p: Positionnement, dateFr: (String) -> String): String = buildString {
        append(p.elementLibelle).append(", ")
        append(niveauLisible(p)?.let { "${libelleStatut(p.statut).lowercase()} : $it" } ?: libelleStatut(p.statut).lowercase())
        append(", le ").append(dateFr(p.date))
        p.motifNonEvaluable?.let { append(", motif interne : ").append(libelleMotifNonEvaluable(it).lowercase()) }
        if (p.annuleLe != null) append(", annulé")
        if (p.elementRetire) append(", élément retiré du référentiel")
    }
}

// ---------- Appels ----------

suspend fun ApiClient.competencesCours(): List<CoursCompetences> =
    get("/competences/cours", ListSerializer(CoursCompetences.serializer()))

suspend fun ApiClient.competencesCoursEleves(coursId: String): List<EleveCours> =
    get("/competences/cours/${ApiClient.seg(coursId)}/eleves", ListSerializer(EleveCours.serializer()))

suspend fun ApiClient.competencesNational(): ReferentielNational =
    get("/competences/national", ReferentielNational.serializer())

suspend fun ApiClient.competencesReferentiels(): List<ReferentielCompetence> =
    get("/competences/referentiels", ListSerializer(ReferentielCompetence.serializer()))

suspend fun ApiClient.competencesVersion(versionId: String): VersionDetail =
    get("/competences/versions/${ApiClient.seg(versionId)}", VersionDetail.serializer())

suspend fun ApiClient.competencesEchelleElement(elementId: String): EchelleElement =
    get("/competences/elements/${ApiClient.seg(elementId)}/echelle", EchelleElement.serializer())

suspend fun ApiClient.competencesPositionnements(eleveId: String): List<Positionnement> =
    get("/competences/eleves/${ApiClient.seg(eleveId)}/positionnements", ListSerializer(Positionnement.serializer()))

/** `cle` : même clé pour la même saisie tant que l'issue est incertaine (voir `ClesIntention`). */
suspend fun ApiClient.positionner(corps: PositionnerBody, cle: String? = null): Positionnement =
    post("/competences/positionnements", json.encodeToString(PositionnerBody.serializer(), corps), Positionnement.serializer(), cle = cle)

suspend fun ApiClient.annulerPositionnement(id: String, motif: String, cle: String? = null): Positionnement =
    post(
        "/competences/positionnements/${ApiClient.seg(id)}/annulation",
        json.encodeToString(AnnulerPositionnementBody.serializer(), AnnulerPositionnementBody(motif)),
        Positionnement.serializer(),
        cle = cle,
    )

/** Positionner un élève (socle 22) : personnel qui a le droit `competences.evaluer`. Le serveur juge l'élève et la période. */
val MODULE_POSITIONNER_COMPETENCES = Module("POSITIONNER_COMPETENCES", "Positionner", 238, "valide")

val DECLARATION_POSITIONNER_COMPETENCES = declarer(MODULE_POSITIONNER_COMPETENCES) { it.profil == Profil.PERSONNEL && it.a(CompetencesPersonnel.ACTION_EVALUER) }
