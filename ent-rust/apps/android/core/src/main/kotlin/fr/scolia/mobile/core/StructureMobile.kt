package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.LocalDate

// ---------- Structure sur mobile (socle 5, lot « mes classes et calendrier ») ----------
// Sources : `ent-types/src/referentiel.rs` (`EnseignementDto`) et `ent-db/src/referentiel_structure.rs` (`JourCalendrier`) ;
// routes `GET /referentiel/mes-enseignements` et `GET /referentiel/calendrier` (déjà versées, aucune route ajoutée).
// Conception (`docs/socles/05_STRUCTURE.md`, « Mobile ») : « mes cours et mes groupes » en lecture et calendrier ;
// **aucune gestion de structure sur mobile** (tâche complexe, D-003). Le serveur décide de tout (le calendrier exige le droit
// de lecture du référentiel : un refus masque simplement la section).

/** Un enseignement du professeur : classe entière ou groupe, avec sa matière et son effectif (borné à sa portée). */
@Serializable
data class Enseignement(
    @SerialName("service_id") val serviceId: String,
    /** `classe` ou `groupe`. */
    val nature: String,
    @SerialName("cible_code") val cibleCode: String,
    @SerialName("classe_code") val classeCode: String = "",
    @SerialName("matiere_libelle") val matiereLibelle: String = "",
    val effectif: Long = 0,
    @SerialName("professeur_principal") val professeurPrincipal: Boolean = false,
    /** Libellé prêt à afficher : « Allemand · 4B-ALL (groupe) ». */
    val libelle: String = "",
)

/** Un jour neutralisé du calendrier : `vacances`, `ferie`, `ferme`, `banalise` ou `fermeture`. */
@Serializable
data class JourCalendrier(
    val jour: String,
    val kind: String,
    val libelle: String,
    @SerialName("site_id") val siteId: String? = null,
)

/** Plusieurs jours consécutifs de même nature et de même libellé. */
data class PeriodeFermee(val du: String, val au: String, val kind: String, val libelle: String)

object StructureMobile {
    /** Fenêtre du calendrier affichée : 120 jours (le serveur accepte jusqu'à 800). */
    const val HORIZON_JOURS = 120L

    fun libelleKind(kind: String): String = when (kind) {
        "vacances" -> "Vacances"
        "ferie" -> "Jour férié"
        "ferme" -> "Établissement fermé"
        "fermeture" -> "Fermeture"
        "banalise" -> "Journée banalisée"
        else -> kind
    }

    fun libelleNature(e: Enseignement): String = if (e.nature == "groupe") "Groupe" else "Classe entière"

    /** Libellé du serveur, sinon reconstruit : « Allemand · 4B-ALL (groupe) ». */
    fun titre(e: Enseignement): String = e.libelle.ifBlank {
        listOf(e.matiereLibelle.ifBlank { "—" }, e.cibleCode).joinToString(" · ") + if (e.nature == "groupe") " (groupe)" else ""
    }

    fun detail(e: Enseignement): String = listOfNotNull(
        libelleNature(e),
        if (e.effectif == 1L) "1 élève" else "${e.effectif} élèves",
        "professeur principal".takeIf { e.professeurPrincipal },
    ).joinToString(" — ")

    /** Regroupe les jours consécutifs de même nature et libellé (les week-ends compris sont déjà des lignes du serveur ou une coupure). */
    fun periodes(jours: List<JourCalendrier>): List<PeriodeFermee> {
        val tries = jours.mapNotNull { j -> runCatching { LocalDate.parse(j.jour.take(10)) }.getOrNull()?.let { it to j } }
            .sortedWith(compareBy({ it.second.kind }, { it.second.libelle }, { it.first }))
        val out = mutableListOf<Triple<LocalDate, LocalDate, JourCalendrier>>()
        for ((d, j) in tries) {
            val dernier = out.lastOrNull()
            if (dernier != null && dernier.third.kind == j.kind && dernier.third.libelle == j.libelle && dernier.second.plusDays(1) >= d) {
                out[out.size - 1] = Triple(dernier.first, if (d > dernier.second) d else dernier.second, dernier.third)
            } else {
                out += Triple(d, d, j)
            }
        }
        return out.sortedBy { it.first }.map { (a, b, j) -> PeriodeFermee(a.toString(), b.toString(), j.kind, j.libelle) }
    }

    /** « 20/12/2026 » ou « du 20/12/2026 au 03/01/2027 ». */
    fun quand(p: PeriodeFermee, dateFr: (String) -> String): String =
        if (p.du == p.au) dateFr(p.du) else "du ${dateFr(p.du)} au ${dateFr(p.au)}"
}

// ---------- Appels ----------

suspend fun ApiClient.mesEnseignements(jour: String): List<Enseignement> =
    get("/referentiel/mes-enseignements?jour=${ApiClient.q(jour)}", ListSerializer(Enseignement.serializer()))

suspend fun ApiClient.calendrierEtablissement(du: String, au: String): List<JourCalendrier> =
    get("/referentiel/calendrier?du=${ApiClient.q(du)}&au=${ApiClient.q(au)}", ListSerializer(JourCalendrier.serializer()))
