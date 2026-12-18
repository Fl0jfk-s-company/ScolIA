package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Mes colles, côté colleur de CPGE (socle 51, PBA4 mobile). */
class ColleCpgeTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val colles = """[
      {"id":"c2","trinome_id":"t1","matiere_id":"m1","matiere_libelle":"Mathématiques","colleur_agent_id":"a1","creneau_debut":"2027-03-10T15:00:00Z","duree_minutes":60,"salle_id":null,"etat":"prevue"},
      {"id":"c1","trinome_id":"t1","matiere_id":"m1","colleur_agent_id":"a1","creneau_debut":"2027-03-10T07:30:00Z","duree_minutes":90,"salle_id":"s1","etat":"faite"}]"""

    @Test
    fun module_pour_le_colleur_ou_la_coordination() {
        val colleur = listOf(Droit("cpge.colles", "etablissement"))
        val coordination = listOf(Droit("postbac.cpge", "etablissement"))
        assertTrue(Capacites.espacePour(me("prof"), colleur).contient(MODULE_COLLES))
        assertTrue(Capacites.espacePour(me("prof"), coordination).contient(MODULE_COLLES))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(MODULE_COLLES))
        assertFalse(Capacites.espacePour(me("parent"), colleur).contient(MODULE_COLLES))
        assertFalse(Capacites.espacePour(me("eleve"), colleur).contient(MODULE_COLLES))
    }

    @Test
    fun colles_du_jour_dans_l_ordre() = runTest {
        val s = FauxServeur(mapOf("GET /postbac/cpge/colles" to ReponseHttp(200, colles)))
        val l = ColleCpge.ordonner(client(s).mesCollesDuJour())
        assertEquals(listOf("c1", "c2"), l.map { it.id })
        // Mars : Paris est en UTC+1.
        assertEquals("Colle · 08:30", ColleCpge.titre(l[0]), "sans nom de matière")
        assertEquals("Mathématiques · 16:00", ColleCpge.titre(l[1]))
        assertEquals("1 h 30 · Faite", ColleCpge.detail(l[0]))
        assertEquals("1 h · À faire", ColleCpge.detail(l[1]))
    }

    @Test
    fun notes_courantes_et_libelles() = runTest {
        val s = FauxServeur(mapOf(
            "GET /postbac/cpge/colles/c1/membres" to ReponseHttp(200, """[{"id":"e1","libelle":"Luc Martin"},{"id":"e2","libelle":"Zoé Durand"},{"id":"e3","libelle":"Ana Roy"}]"""),
            "GET /postbac/cpge/colles/c1/notes" to ReponseHttp(200, """[
              {"eleve_id":"e1","version":1,"absent":false,"note":11.0,"appreciation":null},
              {"eleve_id":"e1","version":2,"absent":false,"note":14.5,"appreciation":"Bien"},
              {"eleve_id":"e2","version":1,"absent":true,"note":null,"appreciation":null}]"""),
        ))
        val c = client(s)
        val m = c.membresColle("c1")
        val n = c.notesColle("c1")
        assertEquals(listOf("Luc Martin", "Zoé Durand", "Ana Roy"), m.map { it.libelle })
        assertEquals("14,5/20", ColleCpge.libelleNote(ColleCpge.noteCourante("e1", n)))
        assertEquals("Absent", ColleCpge.libelleNote(ColleCpge.noteCourante("e2", n)))
        assertEquals("Pas encore noté", ColleCpge.libelleNote(ColleCpge.noteCourante("e3", n)))
        assertEquals("12/20", ColleCpge.libelleNote(NoteColle("e", 1, false, 12.0)))
    }

    @Test
    fun saisie_et_corps() {
        assertEquals(14.5, ColleCpge.lireNote(" 14,5 "))
        assertNull(ColleCpge.lireNote("abc"))
        assertNull(ColleCpge.erreurSaisie("14", false, ""))
        assertNull(ColleCpge.erreurSaisie("", true, ""), "un absent n'a pas besoin de note")
        assertEquals("Saisis une note ou marque l'élève absent.", ColleCpge.erreurSaisie("  ", false, ""))
        assertEquals("La note doit être un nombre.", ColleCpge.erreurSaisie("x", false, ""))
        assertEquals("La note est comprise entre 0 et 20.", ColleCpge.erreurSaisie("21", false, ""))
        assertEquals("La note est comprise entre 0 et 20.", ColleCpge.erreurSaisie("-1", false, ""))
        assertEquals("L'appréciation est trop longue.", ColleCpge.erreurSaisie("10", false, "x".repeat(601)))
        val b = ColleCpge.corps("e1", "14,5", false, "  Bien  ")
        assertEquals(NoteColleBody("e1", 14.5, false, "Bien"), b)
        assertEquals(NoteColleBody("e1", null, true, null), ColleCpge.corps("e1", "12", true, " "), "un absent n'envoie jamais de note")
    }

    @Test
    fun envoi_de_la_note() = runTest {
        val s = FauxServeur(mapOf("POST /postbac/cpge/colles/c1/notes" to ReponseHttp(200, "3")))
        val v = client(s).noterColle("c1", ColleCpge.corps("e1", "15", false, ""), "k1")
        assertEquals(3, v)
        assertEquals(1, s.recues.size)
        assertTrue(s.recues[0].corps!!.contains("\"eleve_id\":\"e1\""))
        assertTrue(s.recues[0].corps!!.contains("\"note\":15.0"))
    }

    @Test
    fun refus_du_serveur_remonte() = runTest {
        val s = FauxServeur(mapOf("GET /postbac/cpge/colles" to ReponseHttp(403, "interdit")))
        runCatching { client(s).mesCollesDuJour() }.let { assertTrue(it.exceptionOrNull() is ErreurApi.Interdit) }
    }
}
