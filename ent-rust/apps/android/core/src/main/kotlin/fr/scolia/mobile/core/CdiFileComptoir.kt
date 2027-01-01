package fr.scolia.mobile.core

import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

// ---------- Comptoir du CDI hors ligne (socle 45, lot BIB9, CDI-258) ----------
// Pendant une coupure, les prêts et les retours sont gardés sur l'appareil, dans le cache chiffré (effacé à la
// déconnexion), au plus trois jours. Chaque opération garde sa clé d'idempotence : la renvoyer ne prête jamais deux fois.
// Le serveur décide au moment de l'envoi ; un refus devient un conflit montré au comptoir, jamais une perte silencieuse.
// Le jeton de la carte (secret) n'est gardé que jusqu'à l'envoi du prêt et n'est jamais affiché.

@Serializable
data class OperationComptoir(
    val cle: String,
    /** `pret` ou `retour`. */
    val genre: String,
    val code: String,
    val jeton: String? = null,
    val saisiMs: Long,
) {
    override fun toString() = "OperationComptoir($genre, $code)"
}

@Serializable
data class ConflitComptoir(val genre: String, val code: String, val message: String)

@Serializable
data class EtatFileComptoir(
    val attente: List<OperationComptoir> = emptyList(),
    val conflits: List<ConflitComptoir> = emptyList(),
)

class FileComptoir(private val cache: Cache, private val maintenant: () -> Long = System::currentTimeMillis) {
    private val json = Json { ignoreUnknownKeys = true }
    private val envoi = Mutex()

    @Synchronized
    fun etat(): EtatFileComptoir {
        val e = cache.lire(CLE) ?: return EtatFileComptoir()
        if (e.echue(maintenant())) {
            cache.effacer(CLE)
            return EtatFileComptoir()
        }
        return try {
            json.decodeFromString(EtatFileComptoir.serializer(), e.json)
        } catch (x: Exception) {
            EtatFileComptoir()
        }
    }

    @Synchronized
    private fun garder(etat: EtatFileComptoir) {
        if (etat.attente.isEmpty() && etat.conflits.isEmpty()) {
            cache.effacer(CLE)
            return
        }
        val t = maintenant()
        cache.ecrire(CLE, EntreeCache(json.encodeToString(EtatFileComptoir.serializer(), etat), t, t + DUREE_MS, DUREE_MS))
    }

    /** `false` : la file est pleine, rien n'a été gardé. */
    @Synchronized
    fun ajouter(op: OperationComptoir): Boolean {
        val e = etat()
        if (e.attente.size >= MAXIMUM) return false
        garder(e.copy(attente = e.attente + op))
        return true
    }

    @Synchronized
    private fun retirer(cle: String, conflit: ConflitComptoir?) {
        val e = etat()
        garder(EtatFileComptoir(e.attente.filter { it.cle != cle }, e.conflits + listOfNotNull(conflit)))
    }

    @Synchronized
    fun oublierConflits() = garder(etat().copy(conflits = emptyList()))

    /** Envoie dans l'ordre de saisie ; s'arrête à la première issue incertaine (réseau), qui reste en attente. */
    suspend fun synchroniser(envoyer: suspend (OperationComptoir) -> Unit): EtatFileComptoir = envoi.withLock {
        for (op in etat().attente) {
            try {
                envoyer(op)
                retirer(op.cle, null)
            } catch (x: ErreurApi.NonAuthentifie) {
                throw x
            } catch (x: ErreurApi.AppliTropAncienne) {
                throw x
            } catch (x: ErreurApi) {
                if (ClesIntention.incertaine(x)) break
                retirer(op.cle, ConflitComptoir(op.genre, op.code, x.message ?: "Refusé par le serveur."))
            }
        }
        etat()
    }

    companion object {
        private const val CLE = "cdi-file-comptoir"
        const val MAXIMUM = 200
        const val DUREE_MS: Long = 3L * 24 * 60 * 60 * 1000

        fun libelle(op: OperationComptoir) = (if (op.genre == "pret") "Prêt" else "Retour") + " de ${op.code}"

        fun libelleConflit(c: ConflitComptoir) = (if (c.genre == "pret") "Prêt" else "Retour") + " de ${c.code} : ${c.message}"
    }
}

/** Envoi d'une opération gardée, avec la clé d'origine. */
suspend fun ApiClient.envoyerOperationComptoir(op: OperationComptoir) {
    if (op.genre == "pret") ouvrirPretCdi(OuvrirPretCdiBody(op.jeton.orEmpty(), op.code), op.cle) else retourCdi(op.code, op.cle)
}
