package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlin.test.assertFalse

/** Consignes de santé du jour (socle 34, SAN-202) : décodage, listes proposées selon les droits, visibilité. */
class ConsignesSanteTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val liste = """{"audience":"professeurs","jour":"2026-10-05","masques":1,"eleves":[
      {"eleve_id":"e1","nom":"Durand","prenom":"Lina","classe":"5B",
       "consignes":[{"id":"c1","eleve_id":"e1","code":"x","libelle":"Laisser sortir boire","audiences":["professeurs"],"du":"2026-09-01"}],
       "trousses":[{"id":"t1","lieu":"Infirmerie","etat":"manquante"}]}]}"""

    @Test
    fun lecture_de_la_liste() = runTest {
        val s = FauxServeur(mapOf("GET /sante/consignes/du-jour?audience=professeurs" to ReponseHttp(200, liste)))
        val l = client(s).consignesDuJour("professeurs")
        val e = l.eleves.single()
        assertEquals("Lina Durand · 5B", ConsignesSante.nom(e))
        assertEquals("Laisser sortir boire", e.consignes.single().libelle)
        assertEquals("Trousse : Infirmerie (manquante)", ConsignesSante.trousse(e.trousses.single()))
        assertEquals("1 autre(s) élève(s) : voir l'infirmerie.", ConsignesSante.masques(l.masques))
        assertNull(ConsignesSante.masques(0))
    }

    @Test
    fun listes_proposees_selon_les_droits() {
        val prof = ConsignesSante.audiences(listOf(Droit("contraintes.lire", "mes_classes")), true)
        assertEquals(listOf("professeurs"), prof.map { it.first })
        val cantine = ConsignesSante.audiences(listOf(Droit("repas.scanner", "etablissement")), false)
        assertEquals(listOf("restauration"), cantine.map { it.first })
        assertEquals(listOf("aesh"), ConsignesSante.audiences(emptyList(), false).map { it.first })
    }

    @Test
    fun reserve_au_personnel_qui_encadre() {
        val droits = listOf(Droit("repas.scanner", "etablissement"))
        assertTrue(Capacites.espacePour(me("agent"), droits).contient(ConsignesSante.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), droits).contient(ConsignesSante.MODULE))
        assertFalse(Capacites.espacePour(me("agent"), emptyList()).contient(ConsignesSante.MODULE))
    }
}
