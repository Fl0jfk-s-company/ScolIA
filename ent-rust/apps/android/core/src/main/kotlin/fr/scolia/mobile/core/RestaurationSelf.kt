package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import java.security.MessageDigest
import java.time.Instant

// ---------- Restauration (socle 40, lot R10) : QR de l'élève, self avec ou sans réseau, « Mon repas au self » ----------
// Sources : `ent-db/src/restauration_r10.rs` ; routes `GET /repas/qr`, `GET /repas/self/liste-secours`,
// `POST /repas/self/geste`, `GET/POST /repas/mon-repas`, `POST /repas/mon-repas/{id}/annuler`. Le serveur reste juge :
// sans réseau, l'appli affiche ce que dit la liste du jour, garde le geste avec son heure puis l'envoie. La liste ne porte
// ni photo, ni motif, ni argent ; elle est effacée à la fin du jour. Un élève protégé n'est jamais nommé.

@Serializable
data class QrRepas(val jour: String, val charge: String)

@Serializable
data class ServiceSelf(val kind: String, val libelle: String)

@Serializable
data class EleveSelf(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String? = null,
    val prenom: String? = null,
    val classe: String? = null,
    val empreintes: List<String> = emptyList(),
    /** Service → `du`, `non_du` ou `rien`. */
    val droits: Map<String, String> = emptyMap(),
    val consignes: List<String> = emptyList(),
)

@Serializable
data class ListeSelf(
    @SerialName("etablissement_id") val etablissementId: String,
    val jour: String,
    @SerialName("expire_le") val expireLe: String,
    @SerialName("servir_hors_droit") val servirHorsDroit: Boolean = true,
    /** `disponibles`, `sante_desactivee` ou `indisponibles`. */
    val consignes: String = "indisponibles",
    val services: List<ServiceSelf> = emptyList(),
    val eleves: List<EleveSelf> = emptyList(),
)

/** Un passage pas encore accepté par le serveur ; `id` sert de clé d'idempotence, `a` est l'heure du geste (UTC). */
@Serializable
data class GesteSelf(
    val id: String,
    val kind: String,
    val a: String,
    val badge: String? = null,
    @SerialName("eleve_id") val eleveId: String? = null,
)

/** Corps de `POST /repas/self/geste`. */
@Serializable
data class CorpsGesteSelf(
    val badge: String? = null,
    @SerialName("eleve_id") val eleveId: String? = null,
    val kind: String,
    val a: String,
)

@Serializable
data class ResultatGesteSelf(
    val enregistre: Boolean,
    val verte: Boolean,
    val raisons: List<String> = emptyList(),
    val nom: String? = null,
    val prenom: String? = null,
)

@Serializable
data class MonRepas(
    val jour: String,
    @SerialName("activite_id") val activiteId: String,
    val service: String,
    @SerialName("reservation_id") val reservationId: String? = null,
    val servi: Boolean = false,
    @SerialName("peut_reserver") val peutReserver: Boolean = false,
    @SerialName("peut_annuler") val peutAnnuler: Boolean = false,
)

@Serializable
data class ReserverMonRepas(@SerialName("activite_id") val activiteId: String, val jour: String)

/** Ce que l'appli peut dire sans le serveur. `vert` : repas prévu dans la liste du jour. */
data class VerdictSelf(val vert: Boolean, val titre: String, val message: String, val consignes: List<String> = emptyList())

/** Bilan d'un envoi des passages gardés. */
data class EnvoiGestes(
    val envoyes: Int,
    val refuses: Int,
    val restants: Int,
    val motif: String? = null,
    val derniers: List<ResultatGesteSelf> = emptyList(),
)

/** Passages gardés sur le téléphone (logique pure) ; la persistance chiffrée est celle de l'application. */
class JournalSelf {
    private val json = Json { ignoreUnknownKeys = true }
    private var liste: List<GesteSelf> = emptyList()

    fun noter(g: GesteSelf) {
        liste = liste + g
    }

    fun retirer(g: GesteSelf) {
        liste = liste.filterNot { it.id == g.id }
    }

    fun enAttente(): List<GesteSelf> = liste

    /** Écarte les gestes que le serveur n'accepte plus (48 h). Rend leur nombre. */
    fun purgerAnciens(maintenant: Instant): Int {
        val limite = maintenant.minusSeconds(SelfRestauration.VALIDITE_GESTE_S)
        val avant = liste.size
        liste = liste.filter { g -> runCatching { Instant.parse(g.a).isAfter(limite) }.getOrDefault(false) }
        return avant - liste.size
    }

    fun vider() {
        liste = emptyList()
    }

    fun exporter(): String = json.encodeToString(ListSerializer(GesteSelf.serializer()), liste)

    fun importer(texte: String) {
        liste = json.decodeFromString(ListSerializer(GesteSelf.serializer()), texte)
    }
}

/** Logique d'écran pure (testée hors Android). */
object SelfRestauration {
    val MODULE_SELF = Module("SELF", "Self", 214, "valide")
    val MODULE_MON_REPAS = Module("MON_REPAS", "Mon repas au self", 215, "liste")

    val DECLARATION_SELF: DeclarationModule =
        declarer(MODULE_SELF) { c -> c.profil == Profil.PERSONNEL && (c.a("repas.scanner") || c.a("repas.gerer")) }

    val DECLARATION_MON_REPAS: DeclarationModule = declarer(MODULE_MON_REPAS) { c -> c.profil == Profil.PERSONNEL }

    const val CHEMIN_LISTE = "/repas/self/liste-secours"
    const val CHEMIN_GESTE = "/repas/self/geste"
    const val CHEMIN_QR = "/repas/qr"
    const val CHEMIN_MON_REPAS = "/repas/mon-repas"
    const val VALIDITE_GESTE_S: Long = 48L * 3600

    fun cheminAnnulationMonRepas(id: String) = "$CHEMIN_MON_REPAS/${ApiClient.seg(id)}/annuler"

    private fun hacher(etablissement: String, code: String): String {
        val h = MessageDigest.getInstance("SHA-256").digest("$etablissement:$code".toByteArray(Charsets.UTF_8))
        return "h1:" + h.joinToString("") { "%02x".format(it) }
    }

    /** Les empreintes possibles de ce que la caméra a lu (même calcul que le serveur). */
    fun empreintes(etablissement: String, lu: String): List<String> {
        val brut = lu.trim().lowercase()
        val carte = brut.filterNot { it.isWhitespace() || it == '-' }
        return listOf(brut, carte).distinct().map { hacher(etablissement, it) }
    }

    fun trouver(liste: ListeSelf, lu: String): EleveSelf? {
        val e = empreintes(liste.etablissementId, lu).toSet()
        return liste.eleves.firstOrNull { el -> el.empreintes.any { it in e } }
    }

    fun nom(e: EleveSelf?): String =
        if (e == null) "Élève non reconnu"
        else listOfNotNull(e.prenom, e.nom?.uppercase()).joinToString(" ").ifBlank { "Élève protégé" }

    /** Élèves de la liste dont le nom contient la saisie (élève sans carte) ; les protégés ne sont pas cherchables. */
    fun chercher(liste: ListeSelf, saisie: String): List<EleveSelf> {
        val s = saisie.trim().lowercase()
        if (s.length < 2) return emptyList()
        return liste.eleves.filter { e ->
            val n = "${e.prenom.orEmpty()} ${e.nom.orEmpty()}".lowercase()
            val r = "${e.nom.orEmpty()} ${e.prenom.orEmpty()}".lowercase()
            e.nom != null && (n.contains(s) || r.contains(s))
        }.take(20)
    }

    /** Verdict local : indication pour servir ; le serveur tranche à l'envoi. */
    fun verdict(liste: ListeSelf, eleve: EleveSelf?, kind: String, attente: List<GesteSelf>): VerdictSelf {
        val suite = if (liste.servirHorsDroit) "Servir ; le serveur vérifiera." else "Demander au responsable avant de servir."
        if (eleve == null) return VerdictSelf(false, "Pas dans la liste du jour", suite)
        val consignes = if (liste.consignes == "disponibles") eleve.consignes else listOf("Consignes : voir la liste de l'infirmerie")
        val deja = attente.any { g ->
            g.kind == kind && (g.eleveId == eleve.eleveId || g.badge?.let { b -> empreintes(liste.etablissementId, b).any { it in eleve.empreintes } } == true)
        }
        if (deja) return VerdictSelf(false, "Déjà passé sur ce téléphone", "Ne pas compter deux fois.", consignes)
        return when (eleve.droits[kind]) {
            "du" -> VerdictSelf(true, "Repas prévu", "Servir.", consignes)
            "non_du" -> VerdictSelf(false, "Pas de repas prévu aujourd'hui", suite, consignes)
            else -> VerdictSelf(false, "Aucun repas à ce service", suite, consignes)
        }
    }

    /** Service proposé selon l'heure : le soir à partir de 16 h. */
    fun serviceParDefaut(liste: ListeSelf?, heure: Int): String {
        val voulu = if (heure >= 16) "soir" else "midi"
        val kinds = liste?.services?.map { it.kind }.orEmpty()
        return if (kinds.isEmpty() || voulu in kinds) voulu else kinds.first()
    }

    /** Le QR du jour parmi ceux reçus. */
    fun qrDuJour(l: List<QrRepas>, jour: String): QrRepas? = l.firstOrNull { it.jour.take(10) == jour }
}

// ---------- Appels ----------

suspend fun ApiClient.qrRepas(): List<QrRepas> = get(SelfRestauration.CHEMIN_QR, ListSerializer(QrRepas.serializer()))

suspend fun ApiClient.listeSelf(): ListeSelf = get(SelfRestauration.CHEMIN_LISTE, ListeSelf.serializer())

suspend fun ApiClient.envoyerGesteSelf(g: GesteSelf): ResultatGesteSelf =
    post(
        SelfRestauration.CHEMIN_GESTE,
        json.encodeToString(CorpsGesteSelf.serializer(), CorpsGesteSelf(g.badge, g.eleveId, g.kind, g.a)),
        ResultatGesteSelf.serializer(),
        cle = g.id,
    )

suspend fun ApiClient.monRepas(du: String, au: String): List<MonRepas> =
    get("${SelfRestauration.CHEMIN_MON_REPAS}?du=${ApiClient.q(du)}&au=${ApiClient.q(au)}", ListSerializer(MonRepas.serializer()))

suspend fun ApiClient.reserverMonRepas(corps: ReserverMonRepas, cle: String? = null) =
    envoyerSansReponse("POST", SelfRestauration.CHEMIN_MON_REPAS, json.encodeToString(ReserverMonRepas.serializer(), corps), cle = cle)

suspend fun ApiClient.annulerMonRepas(id: String, cle: String? = null) =
    postSansReponse(SelfRestauration.cheminAnnulationMonRepas(id), cle = cle)

/**
 * Envoie les passages gardés, dans l'ordre des gestes. Un refus définitif retire le geste (il est compté) ; une issue
 * incertaine (réseau, serveur) arrête l'envoi et garde le reste. Même règle que l'appel de nuit.
 */
suspend fun ApiClient.envoyerGestesSelf(journal: JournalSelf): EnvoiGestes {
    var envoyes = 0
    var refuses = 0
    var motif: String? = null
    val resultats = mutableListOf<ResultatGesteSelf>()
    for (g in journal.enAttente()) {
        try {
            val r = envoyerGesteSelf(g)
            envoyes++
            resultats += r
            journal.retirer(g)
        } catch (e: ErreurApi.NonAuthentifie) {
            throw e
        } catch (e: ErreurApi.HorsLigne) {
            break
        } catch (e: ErreurApi.Serveur) {
            break
        } catch (e: ErreurApi.DebitDepasse) {
            break
        } catch (e: ErreurApi.AppliTropAncienne) {
            throw e
        } catch (e: ErreurApi.Refus) {
            if (e.reessayerApresS != null) break
            refuses++
            motif = e.message
            journal.retirer(g)
        } catch (e: ErreurApi) {
            refuses++
            motif = e.message
            journal.retirer(g)
        }
    }
    return EnvoiGestes(envoyes, refuses, journal.enAttente().size, motif, resultats)
}
