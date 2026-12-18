package fr.scolia.mobile.core

import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Dispenses de présence vues par la famille (socle 12, AS8). */
class DispensesPresenceTest {
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    @Test
    fun module_pour_la_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(DispensesPresenceModule.DISPENSES_PRESENCE))
        assertFalse(Capacites.espacePour(me("eleve", "x1"), emptyList()).contient(DispensesPresenceModule.DISPENSES_PRESENCE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(DispensesPresenceModule.DISPENSES_PRESENCE))
    }

    @Test
    fun lecture_de_la_reponse_du_serveur_et_tri() {
        val json = Json { ignoreUnknownKeys = true }
        val l = json.decodeFromString(
            ListSerializer(DispensePresenceFamille.serializer()),
            """[{"id":"d1","eleve_id":"e1","eleve_nom":"Léa Martin","portee":"matiere","cible":"EPS","debut":"2026-09-01","fin":"2026-10-01",
                "presence_requise":true,"intitule":null,"origine":"demande","etat":"close","cree_le":"2026-09-01T08:00:00Z"},
               {"id":"d2","eleve_id":"e1","portee":"cours","cible":"EPS · jeudi 08:00–09:00","debut":"2026-12-14","fin":"2027-01-28",
                "presence_requise":false,"intitule":"Piscine du jeudi","origine":"decision","etat":"active"}]""",
        )
        val t = DispensesPresence.tri(l)
        assertEquals("d2", t.first().id)
        assertEquals(
            "Piscine du jeudi · EPS · jeudi 08:00–09:00 · du 14/12/2026 au 28/01/2027 : dispensé de venir : l'absence n'est pas comptée (en cours)",
            DispensesPresence.ligne(t.first()),
        )
        assertEquals("EPS · du 01/09/2026 au 01/10/2026 : présent en cours, dispensé de pratique (terminée)", DispensesPresence.ligne(t.last()))
        assertEquals("le 05/10/2026", DispensesPresence.periode(l.first().copy(debut = "2026-10-05", fin = "2026-10-05")))
        assertEquals("pas une date", DispensesPresence.date("pas une date"))
    }
}
