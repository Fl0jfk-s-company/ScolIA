package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Vérification des appels du jour, côté vie scolaire (socle 12, mobile) ----------
// Sources : `ent-types/src/vie_scolaire.rs` (`VerificationAppelsDto`, `SeanceSansAppelDto`, `IncoherenceAppelDto`,
// `RelancerAppelBody`), `ent-api/src/vie_scolaire.rs` (`GET /vs/verification-appels`, `POST /vs/appels/relancer`). Le droit
// `appel.verifier` (établissement) ouvre la lecture et la relance. La relance envoie un message au professeur : elle se fait
// après confirmation et ne part pas deux fois (clé d'idempotence). Le serveur juge ; rien n'est déduit ici.
// Aucun cache hors ligne : la liste doit être celle de l'instant.

@Serializable
data class SeanceSansAppel(
    @SerialName("creneau_id") val creneauId: String,
    val classe: String,
    val matiere: String,
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
    /** `non_fait` ou `non_clos`. */
    val etat: String,
    @SerialName("minutes_depuis_debut") val minutesDepuisDebut: Long = 0,
    @SerialName("nb_relances") val nbRelances: Long = 0,
)

@Serializable
data class IncoherenceAppel(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val jour: String,
    /** `absent_puis_present` ou `present_malgre_declaration`. */
    val kind: String,
    val detail: String,
)

@Serializable
data class VerificationAppelsJour(
    val jour: String,
    @SerialName("heure_locale") val heureLocale: String,
    @SerialName("delai_minutes") val delaiMinutes: Int,
    @SerialName("seances_sans_appel") val seancesSansAppel: List<SeanceSansAppel> = emptyList(),
    val incoherences: List<IncoherenceAppel> = emptyList(),
)

@Serializable
data class RelanceAppelBody(@SerialName("creneau_id") val creneauId: String, val jour: String)

object VerificationAppels {
    /** « 08:05:00 » → « 8 h 05 ». */
    fun heure(t: String): String {
        val p = t.split(':')
        if (p.size < 2) return t
        val h = p[0].toIntOrNull() ?: return t
        return "$h h ${p[1]}"
    }

    fun titre(s: SeanceSansAppel) = "${s.classe} · ${s.matiere}"

    fun detail(s: SeanceSansAppel): String {
        val etat = if (s.etat == "non_clos") "Appel commencé, pas clos" else "Appel non fait"
        val relances = when (s.nbRelances) {
            0L -> ""
            1L -> " · relancé 1 fois"
            else -> " · relancé ${s.nbRelances} fois"
        }
        return "${heure(s.heureDebut)} à ${heure(s.heureFin)} · $etat · depuis ${s.minutesDepuisDebut} min$relances"
    }

    /** Les séances les plus en retard d'abord. */
    fun ordonner(l: List<SeanceSansAppel>) = l.sortedByDescending { it.minutesDepuisDebut }

    fun libelleIncoherence(kind: String) = when (kind) {
        "absent_puis_present" -> "Absent puis présent"
        "present_malgre_declaration" -> "Présent malgré une déclaration d'absence"
        else -> kind
    }

    fun nomEleve(i: IncoherenceAppel) = "${i.prenom} ${i.nom}"

    fun resume(v: VerificationAppelsJour): String = when {
        v.seancesSansAppel.isEmpty() && v.incoherences.isEmpty() -> "Tous les appels sont faits et cohérents."
        else -> "${v.seancesSansAppel.size} séance(s) sans appel complet, ${v.incoherences.size} incohérence(s)."
    }

    fun intentionRelance(creneau: String, jour: String) = "vs-relance:$creneau:$jour"
}

suspend fun ApiClient.verificationAppelsJour(): VerificationAppelsJour =
    get("/vs/verification-appels", VerificationAppelsJour.serializer())

/** La relance enregistrée (`201`) : seul l'identifiant est lu. */
@Serializable
data class RelanceAppelRecue(val id: String)

/** Relance le professeur d'une séance sans appel. */
suspend fun ApiClient.relancerAppel(creneauId: String, jour: String, cle: String? = null): RelanceAppelRecue =
    post("/vs/appels/relancer", json.encodeToString(RelanceAppelBody.serializer(), RelanceAppelBody(creneauId, jour)), RelanceAppelRecue.serializer(), cle = cle)

/** « Appels du jour » (socle 12) : la vie scolaire voit les séances sans appel et les incohérences, et relance le professeur. */
val MODULE_VERIFICATION_APPELS = Module("VERIFICATION_APPELS", "Appels du jour", 236, "appels")

val DECLARATION_VERIFICATION_APPELS = declarer(MODULE_VERIFICATION_APPELS) {
    it.profil == Profil.PERSONNEL && it.aEtablissement("appel.verifier")
}
