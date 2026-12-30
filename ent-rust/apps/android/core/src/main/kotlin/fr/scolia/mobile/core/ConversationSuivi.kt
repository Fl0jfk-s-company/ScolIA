package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Suivi d'une conversation (socle 16) : lecture, prise en charge, relance, clôture, « c'est réglé » ----------
// Mêmes routes que le web (`ent-web-api/src/messagerie_suite_a.rs`). Le serveur décide de ce que chacun voit et peut faire.

@Serializable
data class RedirectionAbsence(
    val absent: String,
    @SerialName("jusqu_au") val jusquAu: String,
    val vers: String,
)

@Serializable
data class SuiviFil(
    val etat: String,
    @SerialName("peut_clore") val peutClore: Boolean = false,
    @SerialName("peut_dire_regle") val peutDireRegle: Boolean = false,
    @SerialName("peut_relancer") val peutRelancer: Boolean = false,
    @SerialName("relancee_le") val relanceeLe: String? = null,
    val redirections: List<RedirectionAbsence> = emptyList(),
)

@Serializable
data class LectureParticipant(
    val libelle: String,
    @SerialName("lu_depuis") val luDepuis: String? = null,
    @SerialName("non_lu_apres_3_jours") val nonLuApres3Jours: Boolean = false,
)

@Serializable
data class LectureMessage(
    @SerialName("message_id") val messageId: String,
    val lu: Boolean = false,
    @SerialName("lu_par") val luPar: String? = null,
)

@Serializable
data class PriseEnCharge(val libelle: String, @SerialName("pris_par") val prisPar: String? = null)

@Serializable
data class DisponibiliteFil(val libelle: String? = null)

@Serializable
data class LectureFil(
    val messages: List<LectureMessage> = emptyList(),
    val participants: List<LectureParticipant> = emptyList(),
    @SerialName("prise_en_charge") val priseEnCharge: PriseEnCharge? = null,
    val disponibilite: DisponibiliteFil? = null,
)

/** Phrases affichées sous la conversation (mêmes mots sur les deux applis). */
fun phrasesSuivi(suivi: SuiviFil, lecture: LectureFil): List<String> = buildList {
    suivi.redirections.forEach {
        val p = it.jusquAu.split("-")
        val date = if (p.size == 3) "${p[2]}/${p[1]}/${p[0]}" else it.jusquAu
        add("${it.absent} est absent(e) jusqu'au $date : ${it.vers} reçoit les messages.")
    }
    lecture.priseEnCharge?.let { add(it.libelle + (it.prisPar?.let { n -> " ($n)" } ?: "")) }
    lecture.disponibilite?.libelle?.let { add(it) }
    lecture.messages.lastOrNull()?.let {
        add(if (it.lu) "Votre dernier message a été lu" + (it.luPar?.let { n -> " par $n" } ?: "") + "." else "Votre dernier message n'a pas encore été lu.")
    }
    lecture.participants.forEach {
        val etat = when {
            it.nonLuApres3Jours -> "pas lu depuis plus de 3 jours"
            it.luDepuis != null -> "a lu"
            else -> "n'a pas encore lu"
        }
        add("${it.libelle} : $etat")
    }
}

suspend fun ApiClient.suiviFil(filId: String): SuiviFil =
    get("/messagerie/fils/${ApiClient.seg(filId)}/suivi", SuiviFil.serializer())

suspend fun ApiClient.lectureFil(filId: String): LectureFil =
    get("/messages/fils/${ApiClient.seg(filId)}/lecture", LectureFil.serializer())

suspend fun ApiClient.relancerFil(filId: String, cle: String? = null) =
    postSansReponse("/messagerie/fils/${ApiClient.seg(filId)}/relance", "{}", cle)

suspend fun ApiClient.cloreFil(filId: String, cle: String? = null) =
    postSansReponse("/messagerie/fils/${ApiClient.seg(filId)}/clore", "{}", cle)

suspend fun ApiClient.direFilRegle(filId: String, cle: String? = null) =
    postSansReponse("/messagerie/fils/${ApiClient.seg(filId)}/regle", "{}", cle)
