package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json

// ---------- Santé : fiches d'urgence hors ligne d'une sortie (socle 34, lot S7-min, SAN-223) ----------
// Sources : `ent-db/src/sante_s7.rs` et `sante_s2c.rs`, `POST /sante/sorties/{id}/fiches-hors-ligne` (porteur, responsable ou
// encadrant de la sortie, prête ou en cours ; remise tracée). L'appli garde **exactement la réponse du serveur**, chiffrée,
// jusqu'à `efface_apres` (retour + 24 h, 14 jours au plus) ; elle l'efface aussi à la fin de session et, dès que le réseau le
// permet, à la clôture du volet santé ou au retrait de l'encadrement. **Jamais journalisé** : les `toString` sont masqués.

@Serializable
data class ConsigneSecours(
    val id: String,
    @SerialName("eleve_id") val eleveId: String = "",
    val code: String = "",
    val libelle: String = "",
    val audiences: List<String> = emptyList(),
    val du: String = "",
    val au: String? = null,
    /** Cercle de soins seulement : toujours vide pour un encadrant. */
    val source: String? = null,
    @SerialName("motif_manuelle") val motifManuelle: String? = null,
    @SerialName("retire_le") val retireLe: String? = null,
) {
    override fun toString() = "ConsigneSecours(<masqué>)"
}

@Serializable
data class TrousseSecours(
    val id: String,
    @SerialName("eleve_id") val eleveId: String? = null,
    val lieu: String = "",
    @SerialName("portee_par_eleve") val porteeParEleve: Boolean = false,
    val conservation: String = "",
    val etat: String = "",
    val peremption: String? = null,
)

@Serializable
data class NumeroSecours(val numero: String, val libelle: String = "")

@Serializable
data class NumerosPaysSecours(
    val pays: String = "",
    val general: String = "",
    /** (libellé, numéro). */
    val services: List<List<String>> = emptyList(),
)

@Serializable
data class FicheSecours(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val classe: String? = null,
    @SerialName("date_naissance") val dateNaissance: String? = null,
    val contexte: String = "",
    val niveau: String = "",
    val joignables: List<JoignableSante> = emptyList(),
    val consignes: List<ConsigneSecours> = emptyList(),
    val trousses: List<TrousseSecours> = emptyList(),
    @SerialName("conduite_a_tenir") val conduiteATenir: String? = null,
    @SerialName("consigne_direction") val consigneDirection: String? = null,
    @SerialName("soins_suspendus") val soinsSuspendus: String? = null,
    @SerialName("adultes_formes") val adultesFormes: List<String> = emptyList(),
    val numeros: List<NumeroSecours> = emptyList(),
    @SerialName("consigne_generale") val consigneGenerale: String = "",
    /** Filigrane nominatif fourni par le serveur (nom du lecteur, date). */
    val filigrane: String = "",
) {
    override fun toString() = "FicheSecours(<masqué>)"
}

@Serializable
data class FichesSecours(
    @SerialName("sortie_id") val sortieId: String,
    val titre: String,
    @SerialName("efface_apres") val effaceApres: String,
    @SerialName("note_pays") val notePays: String? = null,
    @SerialName("numeros_pays") val numerosPays: NumerosPaysSecours? = null,
    val fiches: List<FicheSecours> = emptyList(),
) {
    override fun toString() = "FichesSecours(<masqué>)"
}

/** Ce que la vérification lit du récapitulatif santé : seulement la clôture du volet. */
@Serializable
data class VoletSortie(@SerialName("volet_clos") val voletClos: Boolean = false)

@Serializable
private data class EtatSortieLue(val etat: String = "")

@Serializable
private data class SuiviSortie(val sortie: EtatSortieLue, val acces: AccesVoyage = AccesVoyage())

/** Index local (chiffré comme le reste) : aucune donnée de santé. */
@Serializable
data class SortieGardee(
    val sortieId: String,
    val titre: String,
    /** « adresse de l'établissement|utilisateur ». */
    val proprietaire: String,
    val effaceMs: Long,
)

/** Réponse du serveur telle quelle (`brut`, ce qui est gardé) et sa lecture. */
class FichesRecues(val fiches: FichesSecours, val brut: String)

suspend fun ApiClient.fichesSecours(sortieId: String): FichesRecues {
    val brut = postBrutSansCorps("/sante/sorties/${ApiClient.seg(sortieId)}/fiches-hors-ligne")
    return FichesRecues(decoder(brut, FichesSecours.serializer()), brut)
}

suspend fun ApiClient.voletSortie(sortieId: String): VoletSortie =
    get("/sante/sorties/${ApiClient.seg(sortieId)}/recapitulatif", VoletSortie.serializer())

object FichesSecoursRegles {
    const val CLE_INDEX = "sante.fiches_sortie.index"
    const val MENTION = "Données de santé : réservées à l'encadrement de la sortie. Effacées du téléphone après le retour."
    private const val FUSEAU = "Europe/Paris"

    fun cle(sortieId: String) = "sante.fiches_sortie.$sortieId"

    /** Instant d'effacement donné par le serveur, borné à 14 jours ; `null` si illisible ou passé : rien n'est gardé. */
    fun effacement(effaceApres: String, maintenantMs: Long): Long? {
        val fin = try {
            java.time.OffsetDateTime.parse(effaceApres).toInstant().toEpochMilli()
        } catch (e: Exception) {
            return null
        }
        if (fin <= maintenantMs) return null
        return minOf(fin, maintenantMs + DureeCache.PLAFOND_VOYAGE_MS)
    }

    /** Les fiches restent tant que la sortie est prête ou en cours, ou rentrée avec un volet santé encore ouvert. */
    fun aConserver(etat: String, voletClos: Boolean): Boolean =
        etat == "prete" || etat == "en_cours" || (etat == "rentree" && !voletClos)

    fun dateHeure(ms: Long): String =
        java.time.format.DateTimeFormatter.ofPattern("dd/MM/yyyy 'à' HH:mm")
            .format(java.time.Instant.ofEpochMilli(ms).atZone(java.time.ZoneId.of(FUSEAU)))
}

/**
 * Coffre des fiches d'urgence. Il s'appuie sur le [Cache] de l'appli (Android : AES-256-GCM par une clé du Keystore, dossier hors
 * sauvegarde), donc la fin de session (`toutEffacer`) et la purge des entrées échues les effacent aussi.
 */
class CoffreFichesSecours(private val cache: Cache, private val maintenant: () -> Long = { System.currentTimeMillis() }) {
    private val json = Json { ignoreUnknownKeys = true }

    /** `false` : rien n'est gardé (heure d'effacement passée ou illisible). */
    fun garder(proprietaire: String, r: FichesRecues): Boolean {
        val t = maintenant()
        val fin = FichesSecoursRegles.effacement(r.fiches.effaceApres, t)
        if (fin == null) {
            effacer(r.fiches.sortieId)
            return false
        }
        cache.ecrire(FichesSecoursRegles.cle(r.fiches.sortieId), EntreeCache(r.brut, t, fin, DureeCache.PLAFOND_VOYAGE_MS))
        ecrireIndex(index().filter { it.sortieId != r.fiches.sortieId } + SortieGardee(r.fiches.sortieId, r.fiches.titre, proprietaire, fin))
        return true
    }

    /** Fiches encore valides ; une entrée échue ou illisible est effacée, jamais servie. */
    fun lire(sortieId: String): FichesSecours? {
        val cle = FichesSecoursRegles.cle(sortieId)
        val e = cache.lire(cle) ?: return null
        val t = maintenant()
        if (e.echue(t)) {
            cache.effacer(cle)
            return null
        }
        val f = try {
            json.decodeFromString(FichesSecours.serializer(), e.json)
        } catch (x: Exception) {
            cache.effacer(cle)
            return null
        }
        // L'heure du serveur fait foi, même si l'entrée locale dit plus tard.
        if (FichesSecoursRegles.effacement(f.effaceApres, t) == null) {
            cache.effacer(cle)
            return null
        }
        return f
    }

    /** Sorties gardées d'un propriétaire (préfixe « adresse| » ou « adresse|utilisateur »). */
    fun liste(prefixe: String): List<SortieGardee> {
        val tout = index()
        if (tout.isEmpty()) return emptyList()
        val vivantes = tout.filter { lire(it.sortieId) != null }
        if (vivantes.size != tout.size) ecrireIndex(vivantes)
        return vivantes.filter { it.proprietaire.startsWith(prefixe) }
    }

    fun effacer(sortieId: String) {
        cache.effacer(FichesSecoursRegles.cle(sortieId))
        val i = index()
        if (i.any { it.sortieId == sortieId }) ecrireIndex(i.filter { it.sortieId != sortieId })
    }

    fun toutEffacer() {
        index().forEach { cache.effacer(FichesSecoursRegles.cle(it.sortieId)) }
        cache.effacer(FichesSecoursRegles.CLE_INDEX)
    }

    private fun index(): List<SortieGardee> {
        val e = cache.lire(FichesSecoursRegles.CLE_INDEX) ?: return emptyList()
        if (e.echue(maintenant())) {
            cache.effacer(FichesSecoursRegles.CLE_INDEX)
            return emptyList()
        }
        return try {
            json.decodeFromString(ListSerializer(SortieGardee.serializer()), e.json)
        } catch (x: Exception) {
            emptyList()
        }
    }

    private fun ecrireIndex(l: List<SortieGardee>) {
        val t = maintenant()
        val fin = l.maxOfOrNull { it.effaceMs }
        if (fin == null || fin <= t) {
            cache.effacer(FichesSecoursRegles.CLE_INDEX)
            return
        }
        cache.ecrire(
            FichesSecoursRegles.CLE_INDEX,
            EntreeCache(json.encodeToString(ListSerializer(SortieGardee.serializer()), l), t, fin, DureeCache.PLAFOND_VOYAGE_MS),
        )
    }

    /**
     * Avec le réseau : efface les fiches des sorties closes, annulées, renvoyées en préparation, ou que l'utilisateur n'encadre
     * plus. Hors ligne ou serveur en panne : rien ne change. Une session refusée remonte à l'appelant (qui efface tout).
     * Rend `true` si quelque chose a été effacé.
     */
    suspend fun verifier(prefixe: String, client: ApiClient): Boolean {
        var efface = false
        for (s in liste(prefixe)) {
            try {
                val id = ApiClient.seg(s.sortieId)
                val suivi = client.get("/voyages/$id", SuiviSortie.serializer())
                val encadre = suivi.acces.porteur || suivi.acces.encadrant
                val clos = suivi.sortie.etat == "rentree" && client.voletSortie(s.sortieId).voletClos
                if (!encadre || !FichesSecoursRegles.aConserver(suivi.sortie.etat, clos)) {
                    effacer(s.sortieId)
                    efface = true
                }
            } catch (e: ErreurApi.Interdit) {
                effacer(s.sortieId)
                efface = true
            } catch (e: ErreurApi.Introuvable) {
                effacer(s.sortieId)
                efface = true
            } catch (e: ErreurApi.NonAuthentifie) {
                throw e
            } catch (e: ErreurApi.AppliTropAncienne) {
                throw e
            } catch (e: ErreurApi.HorsLigne) {
                return efface
            } catch (e: ErreurApi) {
                // Serveur en panne ou débit : on réessaiera ; l'heure d'effacement reste la limite.
            }
        }
        return efface
    }
}
