package fr.scolia.mobile.core

import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Orientation (socle 37, lot OR2) : mes activités et pointage. */
class OrientationTest {
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
    private val json = Json { ignoreUnknownKeys = true }

    @Test
    fun module_pour_la_direction_le_secretariat_et_les_enseignants() {
        assertTrue(Capacites.espacePour(me("direction"), listOf(Droit("orientation.plan_gerer", "etablissement"))).contient(Module.ORIENTATION))
        assertTrue(Capacites.espacePour(me("administratif"), listOf(Droit("orientation.catalogue_gerer", "etablissement"))).contient(Module.ORIENTATION))
        assertTrue(Capacites.espacePour(me("prof"), listOf(Droit("absences.lire", "mes_classes"))).contient(Module.ORIENTATION))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(Module.ORIENTATION))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(Module.ORIENTATION))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(Module.ORIENTATION))
        assertEquals(Module.PROFIL, Capacites.espacePour(me("direction"), listOf(Droit("orientation.plan_gerer", "etablissement"))).modules.last())
    }

    @Test
    fun la_plage_est_a_l_heure_de_paris() {
        // Hiver (UTC+1) puis été (UTC+2).
        assertEquals("14/01/2027 de 09:00 à 12:00", Orientation.plage("2027-01-14T08:00:00Z", "2027-01-14T11:00:00Z"))
        assertEquals("10/06/2027 de 09:00 à 12:30", Orientation.plage("2027-06-10T07:00:00Z", "2027-06-10T10:30:00Z"))
        assertTrue(Orientation.plage("2027-06-10T07:00:00Z", "2027-06-11T10:30:00Z").startsWith("du 10/06/2027 09:00"))
        assertEquals("pas une date", Orientation.plage("pas une date", "x"))
    }

    @Test
    fun lecture_des_activites_et_des_participants() {
        val a = json.decodeFromString(
            ActiviteOrientation.serializer(),
            """{"id":"a1","annee_id":"y","type_id":"t","type_libelle":"Forum","titre":"Forum des métiers","debut":"2027-01-14T08:00:00Z","fin":"2027-01-14T11:00:00Z","lieu":null,"capacite":null,"mode_public":"impose","etat":"publiee","inscrits":24,"en_attente":0,"version":3}""",
        )
        assertEquals("Forum des métiers", a.titre)
        assertEquals(24L, a.inscrits)
        val p = json.decodeFromString(
            ListSerializer(ParticipantOrientation.serializer()),
            """[{"eleve_id":"e1","nom":"Potter","prenom":"Harry","classe":"4B","inscription":"imposee","presence":"inconnue","source":null,"pointe_le":null},
               {"eleve_id":"e2","nom":"Granger","prenom":"Hermione","classe":null,"inscription":"attente","presence":"inconnue"}]""",
        )
        assertEquals(2, p.size)
        assertTrue(Orientation.peutPointer(a, p[0]))
        assertFalse(Orientation.peutPointer(a, p[1]))
        assertFalse(Orientation.peutPointer(a.copy(etat = "bilan"), p[0]))
        assertEquals("0 sur 1 pointés", Orientation.avancement(p))
        assertEquals("1 sur 1 pointés", Orientation.avancement(listOf(p[0].copy(presence = "present"), p[1])))
    }

    @Test
    fun libelles() {
        assertEquals("Absent excusé", Orientation.libellePresence("excuse"))
        assertEquals("Non pointé", Orientation.libellePresence("inconnue"))
        assertEquals("Liste d'attente", Orientation.libelleInscription("attente"))
        assertEquals("À venir", Orientation.libelleEtat("publiee"))
        assertEquals(listOf("present", "absent", "excuse"), Orientation.PRESENCES)
        assertEquals(Orientation.intention("a", "e", "present"), Orientation.intention("a", "e", "present"))
        assertFalse(Orientation.intention("a", "e", "present") == Orientation.intention("a", "e", "absent"))
    }
}
