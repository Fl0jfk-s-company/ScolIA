package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Remplacements de surveillants sur mobile : décodage, réponse émise, règles d'écran, droits. */
class RemplacementsSurveillantsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val liste = """[{"id":"d1","jour":"2027-01-12","remplace":"C. Martin","mission":"Surveillance du self","lieu":"Self",
        "limite":"2027-01-11T17:00:00Z","etat":"ouverte","invites":2,"invite":true,
        "creneaux":[{"id":"c1","debut":"11:30:00","fin":"13:30:00","retenu":null,"reponses":[{"user_id":"autre","nom":"X","disponible":false},{"user_id":"u1","nom":"Moi","disponible":true}]}]},
        {"id":"d2","jour":"2027-01-10","remplace":"D","mission":"Étude","lieu":null,"limite":"2027-01-09T17:00:00Z","etat":"close","invites":1,"invite":true,"creneaux":[]},
        {"id":"d3","jour":"2027-01-09","remplace":"E","mission":"Portail","lieu":null,"limite":"2027-01-08T17:00:00Z","etat":"ouverte","invites":1,"invite":false,"creneaux":[]}]"""

    @Test
    fun on_voit_ses_demandes_et_on_repond() = runTest {
        val s = FauxServeur(mapOf(
            "GET /personnels/remplacements-surveillants" to ReponseHttp(200, liste),
            "POST /personnels/remplacements-surveillants/d1/reponses" to ReponseHttp(200, liste),
        ))
        val c = client(s)
        val m = RemplacementsSurveillants.miennes(c.remplacementsSurveillants())
        // La demande vue seulement parce qu'on la gère n'apparaît pas ; l'ouverte passe avant la pourvue.
        assertEquals(listOf("d1", "d2"), m.map { it.id })
        assertEquals("12/01/2027 : Surveillance du self", RemplacementsSurveillants.titre(m[0]))
        assertEquals("Remplace C. Martin, Self", RemplacementsSurveillants.detail(m[0]))
        val creneau = m[0].creneaux[0]
        assertEquals("11:30 - 13:30", RemplacementsSurveillants.horaire(creneau))
        assertEquals(true, RemplacementsSurveillants.maReponse(creneau, "u1"))
        assertEquals("Pas encore répondu", RemplacementsSurveillants.libelleReponse(RemplacementsSurveillants.maReponse(creneau, "u2")))
        c.repondreRemplacement("d1", "c1", false)
        assertEquals("""{"reponses":[["c1",false]]}""", s.recues.last().corps)
    }

    @Test
    fun le_module_est_pour_le_personnel_seulement() {
        fun me(role: String, eleve: String? = null) = Me("u1", "x@y.fr", "e1", role, eleve)
        assertTrue(Capacites.espacePour(me("secretariat"), emptyList()).contient(RemplacementsSurveillants.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(RemplacementsSurveillants.MODULE))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(RemplacementsSurveillants.MODULE))
    }
}
