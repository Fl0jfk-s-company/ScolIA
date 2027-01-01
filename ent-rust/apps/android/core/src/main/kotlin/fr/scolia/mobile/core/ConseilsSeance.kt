package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// Conseil de classe (socle 23), routes `/conseils/*` : préparer (avis), puis tenir la séance (émargement, appréciation et
// mentions de chaque élève, clôture). La planification et le procès-verbal restent sur le web. Le serveur reste seul juge.

@Serializable
data class ConseilResume(
    val id: String,
    val classe: String,
    val periode: String,
    @SerialName("debut_local") val debutLocal: String,
    val salle: String? = null,
    val president: String,
    val etat: String,
)

@Serializable
data class AccueilConseils(val conseils: List<ConseilResume> = emptyList())

@Serializable
data class MentionConseil(val id: String, val libelle: String, val archivee: Boolean = false)

@Serializable
data class ParticipantConseil(
    @SerialName("user_id") val userId: String,
    val nom: String,
    val role: String,
    val presence: String,
    @SerialName("confidentialite_acceptee") val confidentialiteAcceptee: Boolean = false,
)

@Serializable
data class EleveSeanceConseil(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    @SerialName("moyenne_generale") val moyenneGenerale: Double? = null,
    val absences: Int = 0,
    @SerialName("absences_non_justifiees") val absencesNonJustifiees: Int = 0,
    val retards: Int = 0,
)

@Serializable
data class FicheConseil(
    val conseil: ConseilResume,
    val participants: List<ParticipantConseil> = emptyList(),
    val eleves: List<EleveSeanceConseil> = emptyList(),
    val mentions: List<MentionConseil> = emptyList(),
    @SerialName("peut_preparer") val peutPreparer: Boolean = false,
    val preside: Boolean = false,
    @SerialName("secretaire_de_seance") val secretaireDeSeance: Boolean = false,
)

@Serializable
data class AvisConseil(@SerialName("eleve_id") val eleveId: String, val nature: String, val texte: String)

@Serializable
data class ExamenConseil(
    @SerialName("eleve_id") val eleveId: String,
    val etat: String,
    @SerialName("appreciation_conseil") val appreciation: String? = null,
    @SerialName("avis_examen") val avisExamen: String? = null,
    @SerialName("proposition_nature") val propositionNature: String? = null,
    @SerialName("proposition_motif") val propositionMotif: String? = null,
    @SerialName("mention_type_ids") val mentions: List<String> = emptyList(),
)

@Serializable
data class AvisConseilBody(@SerialName("eleve_id") val eleveId: String, val nature: String, val texte: String)

@Serializable
data class EmargementConseilBody(@SerialName("user_id") val userId: String, val presence: String, val confidentialite: Boolean = false)

/** Arrêt de l'examen d'un élève. L'avis d'examen et la proposition saisis sur le web sont renvoyés tels quels. */
@Serializable
data class ArretExamenBody(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("appreciation_conseil") val appreciation: String? = null,
    @SerialName("avis_examen") val avisExamen: String? = null,
    @SerialName("proposition_nature") val propositionNature: String? = null,
    @SerialName("proposition_motif") val propositionMotif: String? = null,
    @SerialName("mention_type_ids") val mentions: List<String> = emptyList(),
    @SerialName("motif_modification") val motifModification: String? = null,
)

@Serializable
data class ArretEnLotBody(@SerialName("eleve_ids") val eleveIds: List<String>)

object ConseilsSeance {
    val MODULE = Module("CONSEILS_SEANCE", "Conseil de classe", 236, "liste")

    /** Personnel qui prépare un conseil ; chaque appel est rejugé par le serveur (acteur de CE conseil). */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("conseils.preparer") }

    val PRESENCES = listOf("present" to "Présent", "distance" to "À distance", "excuse" to "Excusé", "absent" to "Absent")

    fun libelleEtat(etat: String) = when (etat) {
        "planifie" -> "Planifié"
        "prepare" -> "En préparation"
        "en_seance" -> "En séance"
        "tenu" -> "Tenu"
        "clos" -> "Clos"
        "annule" -> "Annulé"
        else -> etat
    }

    /** « Moyenne 12,46 · 2 demi-journée(s) d'absence · 1 retard(s) » */
    fun resumeEleve(e: EleveSeanceConseil): String {
        val moyenne = e.moyenneGenerale?.let { "Moyenne " + "%.2f".format(java.util.Locale.ROOT, it).replace('.', ',') } ?: "Pas de moyenne"
        return "$moyenne · ${e.absences} demi-journée(s) d'absence · ${e.retards} retard(s)"
    }

    fun avisValide(texte: String) = texte.trim().let { it.isNotEmpty() && it.length <= 600 }

    /** La séance s'ouvre depuis la préparation, par le président ou le secrétaire. */
    fun peutOuvrirSeance(f: FicheConseil) = f.conseil.etat == "prepare" && (f.preside || f.secretaireDeSeance)

    /** Les avis se ferment à l'ouverture de la séance. */
    fun peutDeposerAvis(f: FicheConseil) = f.peutPreparer && f.conseil.etat == "prepare"

    /** Émarger : président ou secrétaire. */
    fun peutEmarger(f: FicheConseil) = f.conseil.etat == "en_seance" && (f.preside || f.secretaireDeSeance)

    /** Arrêter un examen et clore : le président seul. */
    fun peutArreter(f: FicheConseil) = f.conseil.etat == "en_seance" && f.preside

    /** Élèves sans examen arrêté : ceux que « arrêter les autres sans remarque » concerne. */
    fun restants(f: FicheConseil, examens: List<ExamenConseil>): List<String> {
        val faits = examens.filter { it.etat == "arrete" }.map { it.eleveId }.toSet()
        return f.eleves.map { it.eleveId }.filter { it !in faits }
    }

    /** Corps d'arrêt : garde ce qui n'est pas saisi sur le téléphone (avis d'examen, proposition). Un examen déjà arrêté
     *  exige un motif de modification. */
    fun corpsArret(eleveId: String, appreciation: String, mentions: Set<String>, ancien: ExamenConseil?, motif: String) =
        ArretExamenBody(
            eleveId = eleveId,
            appreciation = appreciation.trim().ifEmpty { null },
            avisExamen = ancien?.avisExamen,
            propositionNature = ancien?.propositionNature,
            propositionMotif = ancien?.propositionMotif,
            mentions = mentions.sorted(),
            motifModification = motif.trim().ifEmpty { null }?.takeIf { ancien?.etat == "arrete" },
        )
}

suspend fun ApiClient.conseilsDeClasse(): List<ConseilResume> = get("/conseils", AccueilConseils.serializer()).conseils

suspend fun ApiClient.ficheConseil(id: String): FicheConseil = get("/conseils/${ApiClient.seg(id)}", FicheConseil.serializer())

suspend fun ApiClient.avisDuConseil(id: String): List<AvisConseil> =
    get("/conseils/${ApiClient.seg(id)}/avis", ListSerializer(AvisConseil.serializer()))

suspend fun ApiClient.deposerAvisConseil(id: String, corps: AvisConseilBody, cle: String? = null) {
    envoyerSansReponse("POST", "/conseils/${ApiClient.seg(id)}/avis", json.encodeToString(AvisConseilBody.serializer(), corps), cle)
}

suspend fun ApiClient.ouvrirSeanceConseil(id: String, cle: String? = null) {
    envoyerSansReponse("POST", "/conseils/${ApiClient.seg(id)}/seance/ouvrir", null, cle)
}

suspend fun ApiClient.emargerConseil(id: String, corps: EmargementConseilBody, cle: String? = null) {
    envoyerSansReponse("POST", "/conseils/${ApiClient.seg(id)}/seance/emargement", json.encodeToString(EmargementConseilBody.serializer(), corps), cle)
}

suspend fun ApiClient.examensConseil(id: String): List<ExamenConseil> =
    get("/conseils/${ApiClient.seg(id)}/examens", ListSerializer(ExamenConseil.serializer()))

suspend fun ApiClient.arreterExamenConseil(id: String, corps: ArretExamenBody, cle: String? = null) {
    envoyerSansReponse("POST", "/conseils/${ApiClient.seg(id)}/examens", json.encodeToString(ArretExamenBody.serializer(), corps), cle)
}

suspend fun ApiClient.arreterEnLotConseil(id: String, eleves: List<String>, cle: String? = null) {
    envoyerSansReponse("POST", "/conseils/${ApiClient.seg(id)}/examens/en-lot", json.encodeToString(ArretEnLotBody.serializer(), ArretEnLotBody(eleves)), cle)
}

suspend fun ApiClient.cloturerSeanceConseil(id: String, cle: String? = null) {
    envoyerSansReponse("POST", "/conseils/${ApiClient.seg(id)}/seance/cloturer", null, cle)
}
