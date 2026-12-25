package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** « Réviser une note » (socle 21 V7, élève et famille) : décodage, requêtes émises, règles d'écran, droits, contrat. */
class RevisionsNotesTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val liste = """[
      {"id":"r1","eleve_id":"e1","evaluation_id":"ev1","evaluation_titre":"Contrôle 1","matiere_libelle":"Maths","message":"Un exercice oublié ?","etat":"repondue","cree_le":"2026-10-02T08:00:00Z","reponse":"Corrigé.","repondue_le":"2026-10-03T08:00:00Z"},
      {"id":"r2","eleve_id":"e1","evaluation_id":"ev2","evaluation_titre":"Dictée","matiere_libelle":"Français","message":"Ma note semble basse.","etat":"ouverte","cree_le":"2026-10-05T08:00:00Z"},
      {"id":"r3","eleve_id":"e1","evaluation_id":"ev3","evaluation_titre":"Exposé","matiere_libelle":"Histoire","message":"Erreur de saisie ?","etat":"ouverte","cree_le":"2026-10-06T08:00:00Z"}]"""

    @Test
    fun lecture_tri_et_etats() = runTest {
        val s = FauxServeur(mapOf("GET /eva/v7/eleves/e%201/revisions" to ReponseHttp(200, liste)))
        val l = RevisionsNotes.trier(client(s).revisionsEleve("e 1"))
        assertEquals(listOf("r3", "r2", "r1"), l.map { it.id })  // ouvertes d'abord, la plus récente en tête
        assertTrue(RevisionsNotes.retirable(l[0]))
        assertFalse(RevisionsNotes.retirable(l[2]))
        assertEquals("En attente de réponse", RevisionsNotes.libelleEtat("ouverte"))
        assertEquals("Réponse reçue", RevisionsNotes.libelleEtat("repondue"))
        assertEquals("Demande retirée", RevisionsNotes.libelleEtat("retiree"))
        assertEquals("Corrigé.", l[2].reponse)
    }

    @Test
    fun message_borne_et_nettoye() {
        assertNull(RevisionsNotes.message("ab"))
        assertNull(RevisionsNotes.message("  a  "))
        assertEquals("abc", RevisionsNotes.message("  abc "))
        assertNull(RevisionsNotes.message("x".repeat(RevisionsNotes.MESSAGE_MAX + 1)))
        assertNotNull(RevisionsNotes.message("x".repeat(RevisionsNotes.MESSAGE_MAX)))
    }

    @Test
    fun demander_et_retirer() = runTest {
        val s = FauxServeur(mapOf(
            "POST /eva/v7/revisions" to ReponseHttp(201, """{"id":"r9","eleve_id":"e1","evaluation_id":"ev1","evaluation_titre":"Contrôle 1","matiere_libelle":"Maths","message":"Bonjour","etat":"ouverte","cree_le":"2026-10-07T08:00:00Z"}"""),
            "POST /eva/v7/revisions/r9/retirer" to ReponseHttp(204, ""),
        ))
        val c = client(s)
        val saisie = RevisionSaisie("e1", "ev1", "Bonjour")
        assertEquals("r9", c.demanderRevision(saisie, "k1").id)
        assertEquals("""{"eleve_id":"e1","evaluation_id":"ev1","message":"Bonjour"}""", s.recues.last().corps)
        assertEquals("revisions-notes-demander:e1:ev1:Bonjour", RevisionsNotes.intentionDemander(saisie))
        assertTrue(RevisionsNotes.intentionDemander(saisie).startsWith(RevisionsNotes.familleDemander(saisie)))
        c.retirerRevision("r9", "k2")
        assertEquals("POST /eva/v7/revisions/r9/retirer", s.recues.last().let { "${it.methode} ${it.url.removePrefix(FauxServeur.BASE)}" })
    }

    @Test
    fun evaluations_demandables() {
        val releve = ReleveV7(
            eleveId = "e1", periodeId = "p1", periodeLibelle = "T1",
            matieres = listOf(
                MatiereReleve(
                    matiereLibelle = "Maths",
                    resultats = listOf(
                        ResultatReleve("ev1", "Contrôle 1", "2026-10-01", baremeM = 20000, revisionPossible = true),
                        ResultatReleve("ev2", "Contrôle 2", "2026-10-08", baremeM = 20000, revisionPossible = true),
                        ResultatReleve("ev3", "Contrôle 3", "2026-10-15", baremeM = 20000, revisionPossible = false),
                    ),
                ),
            ),
        )
        val ouverte = RevisionNote("r1", "e1", "ev2", "Contrôle 2", "Maths", "Bonjour", "ouverte", "2026-10-09T08:00:00Z")
        val retiree = ouverte.copy(id = "r0", evaluationId = "ev1", etat = "retiree")
        // ev2 a déjà une demande ouverte, ev3 n'est pas révisable ; une demande retirée ne bloque pas ev1.
        assertEquals(listOf("ev1"), RevisionsNotes.demandables(releve, listOf(ouverte, retiree)).map { it.evaluationId })
    }

    @Test
    fun le_module_se_montre_aux_eleves_et_aux_familles() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(RevisionsNotes.MODULE))
        assertTrue(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(RevisionsNotes.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(RevisionsNotes.MODULE))
        assertFalse(Capacites.espacePour(me("direction"), emptyList()).contient(RevisionsNotes.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "revisions_notes",
            mapOf(
                "liste" to { c -> c.revisionsEleve("e1") },
                "demander" to { c -> c.demanderRevision(RevisionSaisie("e1", "ev1", "Bonjour")) },
                "retirer" to { c -> c.retirerRevision("r1") },
            ),
        )
    }
}
