package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Inclusion : réunions et bilans (socle 35, lots IN5a et IN5b) ----------
// Sources : `ent-api/src/inclusion_in5a.rs`, `inclusion_in5b.rs`. Planifier, reporter, annuler, convoquer, tenir, compte rendu, diffusion
// du relevé codé, bilans des professeurs ; « mes convocations » (`GET /inclusion/mes-convocations`, déjà couvert par `InclusionIn10b.kt`).
// Le serveur juge (gestionnaire, rédacteur, qualité du convoqué) ; santé indirecte : jamais de cache hors ligne.

@Serializable
data class ConvoqueVue(
    val id: String,
    val qualite: String,
    val libelle: String? = null,
    val present: Boolean? = null,
)

@Serializable
data class ReunionVue(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val nature: String,
    val jour: String,
    val heure: String? = null,
    val lieu: String? = null,
    val statut: String,
    @SerialName("annulee_motif") val annuleeMotif: String? = null,
    val reports: Int = 0,
    @SerialName("diffuse_le") val diffuseLe: String? = null,
    val convoques: List<ConvoqueVue> = emptyList(),
    val decisions: List<DecisionConvocation> = emptyList(),
)

@Serializable
data class CompteRenduVue(val id: String, val le: String, val texte: String)

@Serializable
data class CompteRenduAjoute(val id: String, val avertissement: Boolean = false)

@Serializable
data class BilanDemande(@SerialName("reunion_id") val reunionId: String, val limite: String? = null)

@Serializable
data class BilanVue(val id: String, val auteur: String, val matiere: String, val texte: String, val le: String)

@Serializable
data class BilansReunion(val demande: BilanDemande? = null, val bilans: List<BilanVue> = emptyList())

@Serializable
data class BilanARediger(
    @SerialName("reunion_id") val reunionId: String,
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val jour: String,
    val limite: String? = null,
    @SerialName("deja_rediges") val dejaRediges: List<String> = emptyList(),
)

@Serializable
data class PlanifierReunionBody(
    @SerialName("eleve_id") val eleveId: String,
    val nature: String,
    val jour: String,
    val heure: String? = null,
    val lieu: String? = null,
)

@Serializable
data class ReporterReunionBody(val jour: String, val heure: String? = null)

@Serializable
data class AnnulerReunionBody(val motif: String)

@Serializable
data class AjouterConvoqueBody(
    val qualite: String,
    @SerialName("agent_id") val agentId: String? = null,
    @SerialName("user_id") val userId: String? = null,
    @SerialName("nom_externe") val nomExterne: String? = null,
)

@Serializable
data class PresenceSaisie(@SerialName("participant_id") val participantId: String, val present: Boolean)

@Serializable
data class DecisionSaisie(val decision: String, @SerialName("mesure_code") val mesureCode: String? = null)

@Serializable
data class TenirReunionBody(val presences: List<PresenceSaisie> = emptyList(), val decisions: List<DecisionSaisie> = emptyList())

@Serializable
data class NouveauCompteRenduBody(val texte: String)

@Serializable
data class DemanderBilansBody(val limite: String? = null)

@Serializable
data class NouveauBilanBody(val matiere: String, val texte: String)

object InclusionReunions {
    val MODULE = Module("INCLUSION_REUNIONS", "Réunions et bilans", 343, "inclusion")

    /** Personnel (gestionnaire, référent ou professeur à qui l'on demande un bilan : le serveur juge). Les familles ont « Convocations ». */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.a("accompagnement.gerer") || c.a("amenagements.lire") || Module.AESH in c.dejaVisibles)
    }

    const val INDISPONIBLE = "Information non disponible."
    const val COMPTE_RENDU_MAX = 4000
    const val BILAN_MAX = 2000
    const val MATIERE_MAX = 80
    val NATURES = listOf("equipe_educative", "ess", "suivi", "bilan")
    /**
     * Qualités qu'on convoque depuis le mobile : le personnel (annuaire ou intervenant extérieur). La famille et l'élève se convoquent
     * par leur compte (`user_id`), qu'aucune route mobile ne donne : cela reste sur le web.
     */
    val QUALITES = listOf("enseignant_referent", "professeur", "aesh", "cpe", "infirmiere", "psychologue", "direction", "autre")

    /** Décisions sans mesure (les décisions de mesure exigent un code du catalogue : web). */
    val DECISIONS = listOf("demande_mdph", "orientation", "autre")
    val MOTIFS_ANNULATION = listOf("indisponibilite", "famille_absente", "sans_objet", "autre")

    fun libelleMotifAnnulation(m: String) = when (m) {
        "indisponibilite" -> "Indisponibilité d'un participant"
        "famille_absente" -> "Famille absente"
        "sans_objet" -> "Réunion sans objet"
        "autre" -> "Autre raison"
        else -> m
    }

    const val AVERTISSEMENT_DIAGNOSTIC = "Ce compte rendu semble contenir un diagnostic. Il est enregistré, mais vérifiez qu'il n'y a que des éléments pédagogiques."
    const val PLANIFIEE = "Réunion planifiée."
    const val REPORTEE = "Réunion reportée."
    const val ANNULEE = "Réunion annulée."
    const val CONVOQUE = "Convoqué."
    const val DECONVOQUE = "Convocation retirée."
    const val TENUE = "Réunion enregistrée comme tenue."
    const val DIFFUSEE = "Relevé diffusé aux familles et à l'élève."
    const val BILANS_DEMANDES = "Bilans demandés aux professeurs."
    const val BILAN_ENVOYE = "Bilan enregistré."

    /** Une réunion se modifie tant qu'elle est prévue ; le relevé ne se diffuse qu'après la tenue, une seule fois. */
    fun modifiable(r: ReunionVue) = r.statut == "planifiee"
    fun diffusable(r: ReunionVue) = r.statut == "tenue" && r.diffuseLe == null
    fun libelleQualite(q: String): String = when (q) {
        "enseignant_referent" -> "Enseignant référent"
        "professeur" -> "Professeur"
        "aesh" -> "AESH"
        "cpe" -> "CPE"
        "infirmiere" -> "Infirmière"
        "psychologue" -> "Psychologue"
        "direction" -> "Direction"
        "autre" -> "Autre intervenant"
        else -> InclusionIn10b.libelleQualite(q)
    }

    fun libelleConvoque(c: ConvoqueVue): String {
        val presence = when (c.present) { true -> " — présent"; false -> " — absent"; null -> "" }
        return (c.libelle?.takeIf { it.isNotBlank() }?.let { "$it, " } ?: "") + libelleQualite(c.qualite) + presence
    }

    fun titre(r: ReunionVue) = "${InclusionIn10b.libelleNature(r.nature)} — ${r.prenom} ${r.nom}"

    fun detail(r: ReunionVue, dateFr: (String) -> String): String =
        listOfNotNull(
            dateFr(r.jour) + (r.heure?.let { " à ${Inclusion.heure(it)}" } ?: ""),
            r.lieu?.takeIf { it.isNotBlank() },
            if (r.reports > 0) (if (r.reports == 1) "reportée 1 fois" else "reportée ${r.reports} fois") else null,
        ).joinToString(" — ")

    /** Les réunions à venir d'abord (jour croissant), puis les passées (jour décroissant). */
    fun trier(l: List<ReunionVue>): List<ReunionVue> {
        val (avenir, passees) = l.partition { it.statut == "planifiee" }
        return avenir.sortedWith(compareBy({ it.jour }, { it.heure ?: "" }, { it.id })) +
            passees.sortedWith(compareByDescending<ReunionVue> { it.jour }.thenBy { it.id })
    }

    /** `null` : recevable. `jour` au format AAAA-MM-JJ, `heure` facultative. */
    fun erreurPlanification(eleveId: String?, nature: String?, jour: String, heure: String): String? = when {
        eleveId.isNullOrBlank() -> "Choisissez l'élève."
        nature == null || nature !in NATURES -> "Choisissez le type de réunion."
        !InclusionAesh.dateValide(jour) -> "Indiquez la date (AAAA-MM-JJ)."
        heure.isNotBlank() && InclusionAesh.heureServeur(heure) == null -> "Heure invalide (par exemple 14 h 30)."
        else -> null
    }

    fun corpsPlanification(eleveId: String, nature: String, jour: String, heure: String, lieu: String) =
        PlanifierReunionBody(eleveId, nature, jour.trim(), InclusionAesh.heureServeur(heure)?.takeIf { heure.isNotBlank() }, lieu.trim().ifBlank { null })

    fun erreurReport(jour: String, heure: String): String? = when {
        !InclusionAesh.dateValide(jour) -> "Indiquez la nouvelle date (AAAA-MM-JJ)."
        heure.isNotBlank() && InclusionAesh.heureServeur(heure) == null -> "Heure invalide (par exemple 14 h 30)."
        else -> null
    }

    fun corpsReport(jour: String, heure: String) = ReporterReunionBody(jour.trim(), InclusionAesh.heureServeur(heure)?.takeIf { heure.isNotBlank() })

    private fun longueur(s: String) = s.trim().let { it.codePointCount(0, it.length) }

    fun erreurMotif(motif: String?): String? = if (motif == null || motif !in MOTIFS_ANNULATION) "Choisissez le motif." else null

    fun erreurCompteRendu(texte: String): String? = when {
        longueur(texte) == 0 -> "Écrivez le compte rendu."
        longueur(texte) > COMPTE_RENDU_MAX -> "Un compte rendu de $COMPTE_RENDU_MAX caractères au plus."
        else -> null
    }

    fun erreurBilan(matiere: String, texte: String): String? = when {
        longueur(matiere) == 0 -> "Indiquez la matière."
        longueur(matiere) > MATIERE_MAX -> "Une matière de $MATIERE_MAX caractères au plus."
        longueur(texte) == 0 -> "Écrivez le bilan."
        longueur(texte) > BILAN_MAX -> "Un bilan de $BILAN_MAX caractères au plus."
        else -> null
    }

    /** Personnel de l'annuaire (`agent_id`) ou intervenant extérieur (nom libre, 80 caractères au plus) : l'un ou l'autre, jamais les deux. */
    fun erreurConvoque(qualite: String?, agentId: String?, nomExterne: String): String? = when {
        qualite == null || qualite !in QUALITES -> "Choisissez la qualité."
        agentId.isNullOrBlank() && nomExterne.isBlank() -> "Choisissez la personne dans l'annuaire ou indiquez le nom."
        !agentId.isNullOrBlank() && nomExterne.isNotBlank() -> "Choisissez la personne dans l'annuaire, ou indiquez un nom : pas les deux."
        nomExterne.trim().length > 80 -> "Un nom de 80 caractères au plus."
        else -> null
    }

    fun corpsConvoque(qualite: String, agentId: String?, nomExterne: String) =
        if (!agentId.isNullOrBlank()) AjouterConvoqueBody(qualite, agentId = agentId) else AjouterConvoqueBody(qualite, nomExterne = nomExterne.trim())

    fun corpsTenue(presents: Map<String, Boolean>, decisions: List<String>) =
        TenirReunionBody(presents.map { PresenceSaisie(it.key, it.value) }.sortedBy { it.participantId }, decisions.map { DecisionSaisie(it) })

    fun libelleDemande(d: BilanDemande?, dateFr: (String) -> String): String = when {
        d == null -> "Aucun bilan demandé."
        d.limite != null -> "Bilans demandés, à rendre avant le ${dateFr(d.limite)}."
        else -> "Bilans demandés, sans date limite."
    }

    fun libelleABilan(b: BilanARediger, dateFr: (String) -> String): String =
        "${b.prenom} ${b.nom} — réunion du ${dateFr(b.jour)}" + (b.limite?.let { ", à rendre avant le ${dateFr(it)}" } ?: "")

    fun intentionPlanifier(c: PlanifierReunionBody) = "reunion-planifier:${c.eleveId}:${c.nature}:${c.jour}:${c.heure.orEmpty()}:${c.lieu.orEmpty()}"
    fun intentionReport(id: String, c: ReporterReunionBody) = "reunion-report:$id:${c.jour}:${c.heure.orEmpty()}"
    fun intentionAnnulation(id: String, c: AnnulerReunionBody) = "reunion-annulation:$id:${c.motif}"
    fun intentionConvoque(id: String, c: AjouterConvoqueBody) = "reunion-convoquer:$id:${c.qualite}:${c.agentId.orEmpty()}:${c.nomExterne.orEmpty()}"
    fun intentionTenue(id: String) = "reunion-tenue:$id"
    fun intentionCompteRendu(id: String, c: NouveauCompteRenduBody) = "reunion-cr:$id:${c.texte}"
    fun intentionDiffusion(id: String) = "reunion-diffusion:$id"
    fun intentionBilan(id: String, c: NouveauBilanBody) = "reunion-bilan:$id:${c.matiere}:${c.texte}"
    fun intentionDemandeBilans(id: String, c: DemanderBilansBody) = "reunion-bilans-demande:$id:${c.limite.orEmpty()}"
}

// ---------- Appels ----------

suspend fun ApiClient.reunionsEleve(eleveId: String): List<ReunionVue> =
    get("/inclusion/reunions?eleve=${ApiClient.q(eleveId)}", ListSerializer(ReunionVue.serializer()))

suspend fun ApiClient.planifierReunion(corps: PlanifierReunionBody, cle: String? = null): ReunionVue =
    post("/inclusion/reunions", json.encodeToString(PlanifierReunionBody.serializer(), corps), ReunionVue.serializer(), cle = cle)

suspend fun ApiClient.reporterReunion(id: String, corps: ReporterReunionBody, cle: String? = null): ReunionVue =
    post("/inclusion/reunions/${ApiClient.seg(id)}/report", json.encodeToString(ReporterReunionBody.serializer(), corps), ReunionVue.serializer(), cle = cle)

suspend fun ApiClient.annulerReunion(id: String, corps: AnnulerReunionBody, cle: String? = null) {
    postSansReponse("/inclusion/reunions/${ApiClient.seg(id)}/annulation", json.encodeToString(AnnulerReunionBody.serializer(), corps), cle)
}

suspend fun ApiClient.convoquer(id: String, corps: AjouterConvoqueBody, cle: String? = null): ReunionVue =
    post("/inclusion/reunions/${ApiClient.seg(id)}/convoques", json.encodeToString(AjouterConvoqueBody.serializer(), corps), ReunionVue.serializer(), cle = cle)

suspend fun ApiClient.deconvoquer(id: String, participantId: String, cle: String? = null) {
    deleteSansReponse("/inclusion/reunions/${ApiClient.seg(id)}/convoques/${ApiClient.seg(participantId)}", cle)
}

suspend fun ApiClient.tenirReunion(id: String, corps: TenirReunionBody, cle: String? = null): ReunionVue =
    post("/inclusion/reunions/${ApiClient.seg(id)}/tenue", json.encodeToString(TenirReunionBody.serializer(), corps), ReunionVue.serializer(), cle = cle)

suspend fun ApiClient.comptesRendus(id: String): List<CompteRenduVue> =
    get("/inclusion/reunions/${ApiClient.seg(id)}/comptes-rendus", ListSerializer(CompteRenduVue.serializer()))

suspend fun ApiClient.ajouterCompteRendu(id: String, corps: NouveauCompteRenduBody, cle: String? = null): CompteRenduAjoute =
    post("/inclusion/reunions/${ApiClient.seg(id)}/comptes-rendus", json.encodeToString(NouveauCompteRenduBody.serializer(), corps), CompteRenduAjoute.serializer(), cle = cle)

suspend fun ApiClient.diffuserReleve(id: String, cle: String? = null) {
    postSansReponse("/inclusion/reunions/${ApiClient.seg(id)}/diffusion", null, cle)
}

suspend fun ApiClient.bilansReunion(id: String): BilansReunion =
    get("/inclusion/reunions/${ApiClient.seg(id)}/bilans", BilansReunion.serializer())

suspend fun ApiClient.demanderBilans(id: String, corps: DemanderBilansBody, cle: String? = null): BilanDemande =
    post("/inclusion/reunions/${ApiClient.seg(id)}/bilans/demande", json.encodeToString(DemanderBilansBody.serializer(), corps), BilanDemande.serializer(), cle = cle)

suspend fun ApiClient.saisirBilan(id: String, corps: NouveauBilanBody, cle: String? = null): CreeBody =
    post("/inclusion/reunions/${ApiClient.seg(id)}/bilans", json.encodeToString(NouveauBilanBody.serializer(), corps), CreeBody.serializer(), cle = cle)

suspend fun ApiClient.mesBilansARediger(): List<BilanARediger> =
    get("/inclusion/mes-bilans-a-rediger", ListSerializer(BilanARediger.serializer()))
