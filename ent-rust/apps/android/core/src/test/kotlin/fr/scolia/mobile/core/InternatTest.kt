package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.LocalDate
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Internat côté famille (annoncer une absence) et côté surveillant (attendu de la nuit), socle 41. */
class InternatTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    @Test
    fun modules_selon_le_profil() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_INTERNAT_FAMILLE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_INTERNAT_NUIT))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_INTERNAT_FAMILLE))
        val surveillant = Capacites.espacePour(me("vie_scolaire"), listOf(Droit("internat.lire", "etablissement")))
        assertTrue(surveillant.contient(MODULE_INTERNAT_NUIT))
        assertFalse(surveillant.contient(MODULE_INTERNAT_FAMILLE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("cahier.ecrire", "mes_classes"))).contient(MODULE_INTERNAT_NUIT))
    }

    @Test
    fun plage_de_nuits() {
        val jour = LocalDate.of(2026, 6, 5)
        assertEquals("2026-06-05" to "2026-06-05", Internat.plageNuits(jour, 0, 1))
        assertEquals("2026-06-06" to "2026-06-08", Internat.plageNuits(jour, 1, 3))
        assertEquals("2026-06-30" to "2026-07-01", Internat.plageNuits(LocalDate.of(2026, 6, 28), 2, 2))
        assertEquals("2026-06-05" to "2026-06-05", Internat.plageNuits(jour, -3, 0))
    }

    @Test
    fun lecture_ordre_et_libelles() = runTest {
        val json = """[
          {"id":"a1","eleve_id":"e1","du_nuit":"2026-06-05","au_nuit":"2026-06-05","mode":"annonce","statut":"annoncee","tardive":false,"opposition":false},
          {"id":"a2","eleve_id":"e1","du_nuit":"2026-06-10","au_nuit":"2026-06-12","mode":"annonce","statut":"refusee","tardive":true,"opposition":true,"motif_refus_texte":"Examen la veille"}]"""
        val s = FauxServeur(mapOf("GET /internat/eleves/e1/absences" to ReponseHttp(200, json)))
        val l = Internat.ordonner(client(s).absencesInternat("e1"))
        assertEquals(listOf("a2", "a1"), l.map { it.id })
        assertEquals("Du 10/06/2026 au 12/06/2026", Internat.periode(l[0].duNuit, l[0].auNuit))
        assertEquals("La nuit du 05/06/2026", Internat.periode(l[1].duNuit, l[1].auNuit))
        assertEquals("Refusée", Internat.libelleStatutAbsence("refusee"))
        assertEquals("inconnu", Internat.libelleStatutAbsence("inconnu"))
        assertEquals(
            listOf("Annonce tardive : la vie scolaire décide.", "Un titulaire s'oppose : à régler avec l'établissement.", "Motif : Examen la veille"),
            Internat.complements(l[0]),
        )
        assertTrue(Internat.active(l[1]))
        assertFalse(Internat.active(l[0]))
    }

    @Test
    fun annonce_envoyee_au_serveur() = runTest {
        val reponse = """{"id":"a9","eleve_id":"e1","du_nuit":"2026-06-06","au_nuit":"2026-06-07","mode":"annonce","statut":"annoncee"}"""
        val s = FauxServeur(mapOf("POST /internat/absences" to ReponseHttp(200, reponse)))
        val a = client(s).annoncerAbsenceInternat(AnnonceAbsenceInternat("e1", "2026-06-06", "2026-06-07"))
        assertEquals("a9", a.id)
        assertEquals("annoncee", a.statut)
    }

    @Test
    fun attendu_de_la_nuit() = runTest {
        val json = """{"nuit":"2026-06-05","calcule_le":"2026-06-05T19:00:00Z","lignes":[
          {"eleve_id":"e3","nom":"Petit","prenom":"Zoé","protege":false,"chambre_code":"12","lit_numero":2,"statut":"attendu"},
          {"eleve_id":"e1","nom":"Durand","prenom":"Anne","protege":false,"chambre_code":"12","lit_numero":1,"statut":"attendu"},
          {"eleve_id":"e2","nom":null,"prenom":null,"protege":true,"chambre_code":"03","lit_numero":null,"statut":"retire","motif_code":"examen"},
          {"eleve_id":"e4","nom":"Roux","prenom":"Max","protege":false,"statut":"non_attendu"}]}"""
        val s = FauxServeur(mapOf("GET /internat/nuits/2026-06-05/attendu" to ReponseHttp(200, json)))
        val a = client(s).attenduNuit("2026-06-05")
        val l = Internat.ordonnerAttendu(a.lignes)
        assertEquals(listOf("e2", "e1", "e3", "e4"), l.map { it.eleveId })
        assertEquals("Élève protégé", Internat.nomEleve(l[0]))
        assertEquals("Anne Durand", Internat.nomEleve(l[1]))
        assertEquals("Chambre 12 · lit 2", Internat.emplacement(l[2]))
        assertEquals("Sans chambre", Internat.emplacement(l[3]))
        assertEquals("Retiré de l'attendu", Internat.libelleStatutAttendu("retire"))
        assertEquals("2 élèves attendus, 1 retiré", Internat.resume(a.lignes))
        assertEquals("1 élève attendu", Internat.resume(a.lignes.take(1)))
    }
}
