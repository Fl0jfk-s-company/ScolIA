package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.Instant

// ---------- Baux hors ligne et purge à distance (socle 11, lot MB7) ----------
// Sources : `ent-api/src/mobile_baux.rs`. Avant de garder une lecture sur le téléphone, l'appli demande un bail : le serveur fixe
// la fin (l'établissement peut la raccourcir ou interdire), garde l'inventaire et peut ordonner l'effacement. Sans réponse
// (réseau, ancien serveur), la durée locale prudente de `DureeCache` s'applique.

@Serializable
data class BailSaisie(val profil: String, @SerialName("nb_personnes") val nbPersonnes: Int = 0)

@Serializable
data class Bail(
    val id: String,
    val profil: String,
    val libelle: String,
    val sensibilite: String,
    @SerialName("nb_personnes") val nbPersonnes: Int = 0,
    @SerialName("expire_le") val expireLe: String,
) {
    val expireMs: Long? get() = runCatching { Instant.parse(expireLe).toEpochMilli() }.getOrNull()
}

@Serializable
data class OrdrePurge(val id: String, val motif: String)

suspend fun ApiClient.demanderBail(profil: String): Bail =
    post("/mobile/baux", json.encodeToString(BailSaisie.serializer(), BailSaisie(profil)), Bail.serializer())

suspend fun ApiClient.mesBaux(): List<Bail> = get("/mobile/baux", ListSerializer(Bail.serializer()))

suspend fun ApiClient.purgesEnAttente(): List<OrdrePurge> = get("/mobile/purges", ListSerializer(OrdrePurge.serializer()))

suspend fun ApiClient.confirmerPurge(id: String) = postSansReponse("/mobile/purges/${ApiClient.seg(id)}/confirmation")

/** Réponse à « puis-je garder ceci ? ». */
sealed interface Autorisation {
    data class Jusqua(val expireMs: Long) : Autorisation

    /** L'établissement interdit cette donnée hors ligne : ne rien garder. */
    data object Interdite : Autorisation

    /** Pas de réponse utilisable : durée locale seule. */
    data object Inconnue : Autorisation
}

/** Demande et mémorise un bail par profil (au plus une demande par profil tant qu'il n'est pas échu, ou par quart d'heure). */
class Baux(private val client: ApiClient, private val maintenant: () -> Long = System::currentTimeMillis) {
    private data class Memo(val reponse: Autorisation, val revoirMs: Long)

    private val memo = java.util.concurrent.ConcurrentHashMap<String, Memo>()

    suspend fun autorisation(chemin: String, cle: String = ""): Autorisation {
        val profil = profil(chemin)
        val k = "$cle|$profil"
        val t = maintenant()
        memo[k]?.takeIf { t < it.revoirMs }?.let { return it.reponse }
        val reponse = try {
            client.demanderBail(profil).expireMs?.let { Autorisation.Jusqua(it) } ?: Autorisation.Inconnue
        } catch (e: ErreurApi.Refus) {
            if (e.statut == 422) Autorisation.Interdite else Autorisation.Inconnue
        } catch (e: ErreurApi.NonAuthentifie) {
            throw e
        } catch (e: ErreurApi) {
            Autorisation.Inconnue
        }
        val revoir = when (reponse) {
            is Autorisation.Jusqua -> minOf(reponse.expireMs, t + REVOIR_MS)
            else -> t + REVOIR_MS
        }
        memo[k] = Memo(reponse, revoir)
        return reponse
    }

    fun oublier() = memo.clear()

    companion object {
        private const val REVOIR_MS = 15L * 60 * 1000

        fun profil(chemin: String): String {
            val p = chemin.substringBefore('?')
            return when {
                p.startsWith("/appels") -> "appel.jour"
                DureeCache.duJour(chemin) -> "edt.jour"
                p.startsWith("/portail/aujourdhui") -> "aujourdhui.lecture"
                else -> "lecture"
            }
        }

        /**
         * Exécute les ordres d'effacement : efface d'abord, confirme ensuite (un effacement non confirmé est redemandé).
         * Rend le nombre d'ordres exécutés.
         */
        suspend fun executerPurges(client: ApiClient, effacerTout: () -> Unit): Int {
            val ordres = client.purgesEnAttente()
            if (ordres.isEmpty()) return 0
            effacerTout()
            ordres.forEach { client.confirmerPurge(it.id) }
            return ordres.size
        }
    }
}
