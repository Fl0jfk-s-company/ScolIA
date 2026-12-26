package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Écrire à l'établissement, côté famille et élève (socle 16, lot M3 ; R-M26) ----------
// Sources : `ent-api/src/messagerie_m3.rs` (`GET /messagerie/eleves/{id}/boites`, `POST /messagerie/boites/{id}/fils`),
// `ent-db/src/msg_m3.rs` (`BoiteAccueil`, `OuvertureBoite`). Une famille ou un élève écrit à un **service** (vie scolaire,
// secrétariat, infirmerie…), jamais à une personne : le serveur recalcule la matrice « qui peut écrire à qui » à l'envoi et refuse
// sans dire pourquoi. L'appli montre les services proposés (jamais la liste des membres), demande une confirmation, garde le texte
// en cas d'échec. Jamais en cache hors ligne (préfixe `/messagerie/`).

@Serializable
data class HoraireBoite(@SerialName("jour_iso") val jourIso: Int, val debut: String = "", val fin: String = "")

@Serializable
data class BoiteAccueil(
    @SerialName("boite_id") val boiteId: String,
    val libelle: String,
    @SerialName("delai_vise_jours") val delaiViseJours: Int = 0,
    @SerialName("message_accueil") val messageAccueil: String? = null,
    @SerialName("ouverte_maintenant") val ouverteMaintenant: Boolean = true,
    val horaires: List<HoraireBoite> = emptyList(),
    @SerialName("bandeau_urgence") val bandeauUrgence: String = "",
)

@Serializable
data class OuvertureBoite(
    @SerialName("fil_id") val filId: String,
    @SerialName("message_id") val messageId: String = "",
    @SerialName("reponse_auto") val reponseAuto: String? = null,
    val urgence: Boolean = false,
    val accueil: BoiteAccueil? = null,
)

@Serializable
data class NouveauMessageBoite(@SerialName("eleve_id") val eleveId: String, val sujet: String, val corps: String)

object EcrireEtablissement {
    val MODULE = Module("ECRIRE_ETABLISSEMENT", "Écrire à l'établissement", 161, "message")

    /** Famille et élève ; le serveur ne propose que les services joignables pour cet élève. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE || c.profil == Profil.ELEVE }

    const val MAX_SUJET = 200
    const val MAX_MESSAGE = 20_000
    const val AUCUNE_BOITE = "Aucun service ne peut recevoir de message pour le moment. Contactez l'établissement par un autre moyen."
    const val ENVOYE = "Message envoyé."
    const val MESSAGE_COUPURE = "La connexion a échoué : le message n'est peut-être pas parti. Renvoyez-le sans le modifier (il ne sera pas envoyé deux fois) ou vérifiez dans vos messages."
    const val REFUS = "Vous ne pouvez pas écrire à ce service pour cet élève."

    private fun longueur(s: String) = s.codePointCount(0, s.length)
    fun net(s: String): String = s.replace("\r\n", "\n").replace('\r', '\n').trim()

    fun erreur(sujet: String, message: String): String? {
        val s = net(sujet)
        if (s.isEmpty()) return "Donnez un objet à votre message."
        if (longueur(s) > MAX_SUJET) return "Objet de $MAX_SUJET caractères au plus."
        val m = net(message)
        if (m.isEmpty()) return "Écrivez votre message."
        if (longueur(m) > MAX_MESSAGE) return "Message de $MAX_MESSAGE caractères au plus."
        return null
    }

    fun corps(eleveId: String, sujet: String, message: String) = NouveauMessageBoite(eleveId, net(sujet), net(message))

    private val JOURS = listOf("lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche")

    private fun heure(t: String) = if (t.length >= 5) t.substring(0, 5).replace(':', 'h') else t

    /** « lundi 08h00–17h00 » ; jour inconnu rendu tel quel. */
    fun horaire(h: HoraireBoite): String = "${JOURS.getOrNull(h.jourIso - 1) ?: "jour ${h.jourIso}"} ${heure(h.debut)}–${heure(h.fin)}"

    fun detail(b: BoiteAccueil): String = listOfNotNull(
        if (b.delaiViseJours > 0) "réponse visée sous ${b.delaiViseJours} jour${if (b.delaiViseJours > 1) "s" else ""}" else null,
        if (!b.ouverteMaintenant) "fermé en ce moment" else null,
    ).joinToString(" · ")

    fun libelleEnvoye(r: OuvertureBoite): String = ENVOYE + (r.reponseAuto?.takeIf { it.isNotBlank() }?.let { " $it" } ?: "")

    /** Boîtes d'abord par libellé ; ordre stable. */
    fun trier(l: List<BoiteAccueil>) = l.sortedWith(compareBy({ it.libelle.lowercase() }, { it.boiteId }))

    /** Même texte, même service, même élève : même clé ; un texte modifié est une autre intention. */
    fun intention(boiteId: String, c: NouveauMessageBoite) = "ecrire-etablissement:$boiteId:${c.eleveId}:${c.sujet}\u001F${c.corps}"
    fun famille(boiteId: String, eleveId: String) = "ecrire-etablissement:$boiteId:$eleveId:"
}

suspend fun ApiClient.boitesEcrivables(eleveId: String): List<BoiteAccueil> =
    get("/messagerie/eleves/${ApiClient.seg(eleveId)}/boites", kotlinx.serialization.builtins.ListSerializer(BoiteAccueil.serializer()))

suspend fun ApiClient.ecrireABoite(boiteId: String, corps: NouveauMessageBoite, cle: String? = null): OuvertureBoite =
    post("/messagerie/boites/${ApiClient.seg(boiteId)}/fils", json.encodeToString(NouveauMessageBoite.serializer(), corps), OuvertureBoite.serializer(), cle = cle)
