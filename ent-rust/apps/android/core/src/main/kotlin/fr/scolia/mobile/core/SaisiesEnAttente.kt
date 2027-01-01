package fr.scolia.mobile.core

import java.time.LocalDate
import java.time.ZoneId

/**
 * Saisies prises sans réseau et pas encore parties : appel de classe, retenues, appels de voyage, appel de nuit, émargement
 * d'examen. Elles vivent dans un magasin **à part** du cache de lecture (qu'une session expirée efface), rangées par personne
 * et établissement : la même personne les retrouve en se reconnectant, une autre ne les voit ni ne les envoie jamais.
 * La déconnexion volontaire (confirmée) et l'effacement demandé les suppriment.
 */
class SaisiesEnAttente(
    private val magasin: Cache,
    private val maintenant: () -> Long = System::currentTimeMillis,
    private val finDeJournee: () -> Long = {
        LocalDate.now().plusDays(1).atStartOfDay(ZoneId.systemDefault()).toInstant().toEpochMilli()
    },
) {
    val appel = JournalAppelHorsLigne()
    val retenue = JournalRetenue()
    val voyage = JournalAppelsVoyage()
    val nuit = JournalAppelNuit()
    val examen = JournalExamen()

    /** `adresse de l'établissement|identifiant de la personne` ; nul hors session. */
    var proprietaire: String? = null
        private set

    /** Session ouverte ou reprise : recharge les saisies de cette personne, et d'elle seule. */
    fun ouvrir(nouveau: String) {
        if (nouveau == proprietaire) return
        fermer()
        proprietaire = nouveau
        retenirProprietaires(proprietaires() + nouveau)
        relire(APPEL) { appel.importer(it) }
        relire(RETENUE) { retenue.importer(it) }
        relire(VOYAGE) { voyage.importer(it) }
        relire(NUIT) { nuit.importer(it) }
        relire(EXAMEN) { examen.importer(it) }
    }

    /** Session finie ou expirée : plus rien en mémoire ; ce qui n'est pas parti reste sur le téléphone. */
    fun fermer() {
        proprietaire = null
        vider()
    }

    /** Déconnexion voulue par la personne : ses saisies sont supprimées. */
    fun abandonner() {
        NOMS.forEach { n -> cle(n)?.let { magasin.effacer(it) } }
        vider()
    }

    /** Établissement retiré de l'appli : ses saisies, toutes personnes confondues, et elles seules. */
    fun retirer(etablissement: String) {
        val (retires, gardes) = proprietaires().partition { it.startsWith("$etablissement|") }
        retires.forEach { p -> (NOMS + FileComptoir.CLE).forEach { magasin.effacer("$it|$p") } }
        if (proprietaire?.startsWith("$etablissement|") == true) fermer()
        retenirProprietaires(gardes.toSet())
    }

    /** Saisies pas encore parties d'un établissement (avant de le retirer). */
    fun nbDe(etablissement: String): Int = proprietaires().filter { it.startsWith("$etablissement|") }
        .sumOf { p ->
            SaisiesEnAttente(magasin, maintenant, finDeJournee).also { it.ouvrir(p) }.nbEnAttente() +
                FileComptoir(magasin, { p }, maintenant).etat().attente.size
        }

    /** Effacement ordonné : tout le magasin. */
    fun toutEffacer() {
        magasin.toutEffacer()
        vider()
    }

    fun purger() = magasin.purgerEchues(maintenant())

    fun nbEnAttente(): Int =
        appel.nbEnAttente() + retenue.nbEnAttente() + voyage.nbEnAttente() + nuit.enAttente().size + examen.enAttente().size

    // Durées : la journée pour l'appel et les retenues, 24 h la nuit, 14 jours en voyage, 48 h à l'examen (délai du serveur).
    fun enregistrerAppel() = garder(APPEL, appel.nbEnAttente() == 0, finDeJournee()) { appel.exporter() }

    fun enregistrerRetenue() = garder(RETENUE, retenue.nbEnAttente() == 0, finDeJournee()) { retenue.exporter() }

    fun enregistrerVoyage() =
        garder(VOYAGE, voyage.estVide(), maintenant() + DureeCache.PLAFOND_VOYAGE_MS, DureeCache.PLAFOND_VOYAGE_MS) { voyage.exporter() }

    fun enregistrerNuit() = garder(NUIT, nuit.enAttente().isEmpty(), maintenant() + DureeCache.MAX_MS) { nuit.exporter() }

    fun enregistrerExamen() =
        garder(EXAMEN, examen.enAttente().isEmpty(), maintenant() + 2 * DureeCache.MAX_MS, 2 * DureeCache.MAX_MS) { examen.exporter() }

    private fun vider() {
        appel.toutEffacer()
        retenue.toutEffacer()
        voyage.toutEffacer()
        nuit.importer("[]")
        examen.vider()
    }

    // Les noms de fichiers du magasin sont des empreintes : la liste des propriétaires est gardée à part.
    private fun proprietaires(): Set<String> =
        magasin.lire(PROPRIETAIRES)?.json?.lines()?.filter { it.isNotEmpty() }?.toSet() ?: emptySet()

    private fun retenirProprietaires(liste: Set<String>) {
        if (liste.isEmpty()) return magasin.effacer(PROPRIETAIRES)
        val t = maintenant()
        magasin.ecrire(PROPRIETAIRES, EntreeCache(liste.joinToString("\n"), t, t + DureeCache.PLAFOND_VOYAGE_MS, DureeCache.PLAFOND_VOYAGE_MS))
    }

    private fun cle(nom: String): String? = proprietaire?.let { "$nom|$it" }

    private fun garder(nom: String, vide: Boolean, expireMs: Long, plafondMs: Long = DureeCache.MAX_MS, json: () -> String) {
        val c = cle(nom) ?: return
        proprietaire?.let { retenirProprietaires(proprietaires() + it) }
        if (vide) magasin.effacer(c) else magasin.ecrire(c, EntreeCache(json(), maintenant(), expireMs, plafondMs))
    }

    private fun relire(nom: String, importer: (String) -> Unit) {
        val c = cle(nom) ?: return
        val e = magasin.lire(c) ?: return
        if (e.echue(maintenant()) || runCatching { importer(e.json) }.isFailure) magasin.effacer(c)
    }

    private companion object {
        const val PROPRIETAIRES = "saisies.proprietaires"
        const val APPEL = "appel.hors_ligne.journal"
        const val RETENUE = "retenue.hors_ligne.journal"
        const val VOYAGE = "voyage.appels_etape.journal"
        const val NUIT = "internat.appel_nuit.journal"
        const val EXAMEN = "examens.emargement.journal"
        val NOMS = listOf(APPEL, RETENUE, VOYAGE, NUIT, EXAMEN)
    }
}
