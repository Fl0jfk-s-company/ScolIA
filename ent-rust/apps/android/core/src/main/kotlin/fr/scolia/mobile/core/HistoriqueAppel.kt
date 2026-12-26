package fr.scolia.mobile.core

import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// Historique d'une ligne d'appel (`GET /appels/{id}/lignes/{eleve}/historique`) et incohérences d'un appel (`GET /appels/{id}/incoherences`).
// Lecture seule ; le serveur décide qui voit quoi (intervenant de l'appel, vie scolaire, direction). Jamais gardé hors ligne.

@Serializable
data class LigneHistoriqueAppel(
    val version: Int,
    @SerialName("etat_avant") val etatAvant: String? = null,
    @SerialName("etat_apres") val etatApres: String,
    val minutes: Int? = null,
    val canal: String = "",
    @SerialName("motif_code") val motifCode: String? = null,
    @SerialName("motif_texte") val motifTexte: String? = null,
    @SerialName("cree_le") val creeLe: String = "",
)

@Serializable
data class IncoherenceLigneAppel(@SerialName("eleve_id") val eleveId: String, val code: String)

object HistoriqueAppel {
    const val AUCUN = "Aucun changement enregistré pour cet élève."
    const val AUCUNE_INCOHERENCE = "Aucune incohérence détectée."

    private fun etat(code: String?): String = when (code) {
        null -> "—"
        "present" -> "Présent"
        "absent" -> "Absent"
        "retard" -> "En retard"
        "non_pointe" -> "Non pointé"
        "localise" -> "Localisé"
        "attendu_ailleurs" -> "Attendu ailleurs"
        "present_dispense" -> "Présent, dispensé"
        else -> code
    }

    fun libelleCanal(c: String) = when (c) {
        "web" -> "web"
        "mobile" -> "appli"
        "hors_ligne" -> "appli, hors ligne"
        "systeme" -> "système"
        else -> c
    }

    fun libelleMotif(code: String?, texte: String?): String? {
        val base = when (code) {
            null -> null
            "saisie" -> "Saisie"
            "situation" -> "Situation connue"
            "validation" -> "Validation de l'appel"
            "neutralisation" -> "Appel neutralisé"
            "correction_vie_scolaire" -> "Correction de la vie scolaire"
            "exclusion_cours" -> "Exclusion du cours"
            "arrivee_vie_scolaire" -> "Arrivée à la vie scolaire"
            else -> CorrectionAppel.MOTIFS.firstOrNull { it.first == code }?.second ?: code
        }
        return listOfNotNull(base, texte?.takeIf { it.isNotBlank() }).joinToString(" : ").ifBlank { null }
    }

    private val MOMENT: DateTimeFormatter = DateTimeFormatter.ofPattern("dd/MM/yyyy 'à' HH:mm")

    /** « 10/12/2026 à 10:42 », heure de Paris de l'instant UTC envoyé par le serveur ; un format inattendu est rendu tel quel. */
    fun quand(iso: String): String = runCatching { MOMENT.format(Instant.parse(iso).atZone(ZoneId.of("Europe/Paris"))) }.getOrDefault(iso)

    fun titre(l: LigneHistoriqueAppel): String =
        if (l.etatAvant == null) etat(l.etatApres) + (l.minutes?.let { " ($it min)" } ?: "")
        else "${etat(l.etatAvant)} → ${etat(l.etatApres)}" + (l.minutes?.let { " ($it min)" } ?: "")

    fun detail(l: LigneHistoriqueAppel): String =
        listOfNotNull(quand(l.creeLe).takeIf { it.isNotBlank() }, libelleCanal(l.canal).takeIf { it.isNotBlank() }, libelleMotif(l.motifCode, l.motifTexte))
            .joinToString(" · ")

    /** Plus récent d'abord ; ordre stable. */
    fun trier(l: List<LigneHistoriqueAppel>): List<LigneHistoriqueAppel> = l.sortedByDescending { it.version }

    fun libelleIncoherence(code: String) = when (code) {
        "present_malgre_declaration" -> "Marqué présent alors qu'une absence a été déclarée"
        "present_alors_quen_sortie" -> "Marqué présent alors qu'il est en sortie"
        "absent_puis_present" -> "Absent puis présent sur la même journée"
        "exclusion_sans_arrivee" -> "Exclu sans heure d'arrivée"
        else -> code
    }
}

suspend fun ApiClient.historiqueLigneAppel(appelId: String, eleveId: String): List<LigneHistoriqueAppel> =
    get("/appels/${ApiClient.seg(appelId)}/lignes/${ApiClient.seg(eleveId)}/historique", ListSerializer(LigneHistoriqueAppel.serializer()))

suspend fun ApiClient.incoherencesAppel(appelId: String): List<IncoherenceLigneAppel> =
    get("/appels/${ApiClient.seg(appelId)}/incoherences", ListSerializer(IncoherenceLigneAppel.serializer()))
