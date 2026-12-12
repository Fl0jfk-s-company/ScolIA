package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Retards et billets d'entrée (socle 12, lot AS7a) : la vie scolaire enregistre une arrivée tardive ----------
// Sources : `ent-db/src/assiduite_as7.rs` (`BilletEntree`, `RetardVue`), routes `/assiduite/retards`. Le serveur décide de
// tout (droit `localisation.poser`, correction des lignes d'appel, numéro de billet, minutes). Retards collectifs,
// annulation et retards répétés restent sur le web (D-003).

/** Un retard enregistré (`POST` et `GET /assiduite/retards`). */
@Serializable
data class RetardMobile(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_nom") val eleveNom: String = "",
    val jour: String,
    val arrivee: String,
    val minutes: Int,
    @SerialName("motif_code") val motifCode: String,
    @SerialName("motif_libelle") val motifLibelle: String = "",
    val billet: String? = null,
    val compte: Boolean = true,
    @SerialName("lignes_corrigees") val lignesCorrigees: Int = 0,
    val annule: Boolean = false,
)

/** Corps de `POST /assiduite/retards`. */
@Serializable
data class BilletEntreeBody(
    @SerialName("eleve_id") val eleveId: String,
    val arrivee: String,
    @SerialName("motif_code") val motifCode: String,
    val minutes: Int? = null,
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur valide. */
object Retards {
    /** Codes de motifs connus du serveur, dans l'ordre d'affichage. */
    val MOTIFS = listOf("transport", "medical", "famille", "reveil", "sans_motif", "autre")

    const val MESSAGE_COUPURE = "La connexion a échoué : le billet n'est peut-être pas enregistré. Ouvrez la liste des retards du jour avant de recommencer (un billet ne se rejoue pas tout seul)."

    fun libelleMotif(code: String) = when (code) {
        "transport" -> "Transport"
        "medical" -> "Rendez-vous médical"
        "famille" -> "Raison familiale"
        "reveil" -> "Réveil"
        "sans_motif" -> "Sans motif donné"
        "autre" -> "Autre"
        else -> code
    }

    /** « 8:20 », « 08:20 » ou « 08h20 » → `08:20:00` ; `null` si l'heure n'existe pas. */
    fun heure(saisie: String): String? {
        val m = Regex("^\\s*(\\d{1,2})\\s*[:hH]\\s*(\\d{2})\\s*$").matchEntire(saisie) ?: return null
        val h = m.groupValues[1].toInt()
        val mn = m.groupValues[2].toInt()
        if (h !in 0..23 || mn !in 0..59) return null
        return "%02d:%02d:00".format(h, mn)
    }

    fun erreurHeure(saisie: String): String? = if (heure(saisie) == null) "Heure d'arrivée au format 08:20." else null

    /** Minutes facultatives : vide → aucune ; 1 à 600 → valeur ; autre → `null` (voir [erreurMinutes]). */
    fun minutes(saisie: String): Int? = saisie.trim().toIntOrNull()?.takeIf { it in 1..600 }

    fun erreurMinutes(saisie: String): String? =
        if (saisie.isBlank() || minutes(saisie) != null) null else "Les minutes de retard : un nombre de 1 à 600."

    fun corps(eleveId: String, arrivee: String, motif: String, minutes: String): BilletEntreeBody =
        BilletEntreeBody(eleveId, heure(arrivee)!!, motif, if (minutes.isBlank()) null else minutes(minutes))

    /** « 08:20 » à partir de `08:20:00`. */
    fun heureCourte(h: String) = h.take(5)

    fun resume(r: RetardMobile): String {
        val base = "${heureCourte(r.arrivee)} · ${r.minutes} min · ${r.motifLibelle.ifEmpty { libelleMotif(r.motifCode) }}"
        return if (r.billet != null) "$base · billet ${r.billet}" else base
    }

    fun confirmation(r: RetardMobile): String =
        if (r.billet != null) "Billet d'entrée ${r.billet} enregistré (${r.minutes} min)." else "Retard enregistré (${r.minutes} min)."
}

// ---------- Appels ----------

suspend fun ApiClient.enregistrerBilletEntree(corps: BilletEntreeBody): RetardMobile =
    post("/assiduite/retards", json.encodeToString(BilletEntreeBody.serializer(), corps), RetardMobile.serializer())

/** Retards d'aujourd'hui (lecture : `appel.verifier` ; un refus 403 est dit à l'écran). */
suspend fun ApiClient.retardsDuJour(): List<RetardMobile> =
    get("/assiduite/retards", ListSerializer(RetardMobile.serializer()))
