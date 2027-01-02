package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Matériel (socle 44, lot M6) : scan d'étiquette et signalement de panne. */
class MaterielTest {
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    @Test
    fun module_pour_le_personnel_qui_peut_signaler() {
        val prof = Capacites.espacePour(me("prof"), listOf(Droit("agenda.lieux.lire", "etablissement")))
        assertTrue(prof.contient(Module.MATERIEL))
        assertEquals(Module.PROFIL, prof.modules.last())
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(Module.MATERIEL))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("agenda.lieux.lire", "mes_classes"))).contient(Module.MATERIEL))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(Module.MATERIEL))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(Module.MATERIEL))
    }

    @Test
    fun lecture_du_code_de_l_etiquette() {
        assertEquals("INF-014", Materiel.etiquetteDuCode("MAT:INF-014"))
        assertEquals("INF-014", Materiel.etiquetteDuCode("  MAT: INF-014 \n"))
        assertNull(Materiel.etiquetteDuCode("https://lpnb.scolia.fr/rejoindre?invitation=abcdefgh"))
        assertNull(Materiel.etiquetteDuCode("INF-014"))
        assertNull(Materiel.etiquetteDuCode("MAT:"))
        assertNull(Materiel.etiquetteDuCode("MAT:" + "x".repeat(61)))
        assertNull(Materiel.etiquetteDuCode("MAT:a\u0007b"))
        assertEquals("INF-014", Materiel.etiquetteSaisie(" INF-014 "))
        assertNull(Materiel.etiquetteSaisie("  "))
    }

    @Test
    fun memes_bornes_que_le_serveur() {
        assertTrue(Materiel.erreurDescription("  ") != null)
        assertNull(Materiel.erreurDescription("L'image reste noire"))
        assertNull(Materiel.erreurDescription("🔑".repeat(1000)))
        assertTrue(Materiel.erreurDescription("🔑".repeat(1001)) != null)
        assertTrue(Materiel.erreurLieu("") != null)
        assertNull(Materiel.erreurLieu("Salle B12"))
    }

    @Test
    fun code_de_salle() {
        assertEquals("B12", Materiel.salleDuCode(" SALLE:B12 "))
        assertEquals(null, Materiel.salleDuCode("MAT:INF-014"))
        assertEquals(null, Materiel.salleDuCode("SALLE:"))
        val c = Materiel.corpsLieu("", "panne", "haute", "Vidéoprojecteur", "B12")
        assertEquals("B12", c.salleCode)
        assertEquals(null, c.lieuLibelle)
    }

    @Test
    fun corps_intention_et_libelles() {
        val c = Materiel.corpsBien("b1", "panne", "haute", " Écran\tnoir ")
        assertEquals(SignalementMaterielBody(bienId = "b1", nature = "panne", urgence = "haute", description = "Écran noir"), c)
        val json = Json { explicitNulls = false; encodeDefaults = true }
        val o = json.parseToJsonElement(json.encodeToString(SignalementMaterielBody.serializer(), c)).jsonObject
        assertEquals(setOf("bien_id", "nature", "urgence", "description"), o.keys, "lieu absent : non envoyé")
        assertEquals(Materiel.intention(c), Materiel.intention(Materiel.corpsBien("b1", "panne", "haute", "Écran noir")))
        assertNotEquals(Materiel.intention(c), Materiel.intention(Materiel.corpsBien("b1", "panne", "basse", "Écran noir")))
        val l = Materiel.corpsLieu(" Salle B12 ", "securite", "normale", "Fuite")
        assertEquals("Salle B12", l.lieuLibelle)
        assertNull(l.bienId)
        assertEquals("Urgente", Materiel.libelleUrgence("haute"))
        assertEquals("Résolue", Materiel.libelleEtatDemande("resolue"))
        assertEquals("inconnu", Materiel.libelleEtatDemande("inconnu"))
        assertTrue(Materiel.MESSAGE_COUPURE.contains("peut-être"))
    }

    @Test
    fun scan_et_signalement_appellent_les_bonnes_routes() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /materiel/biens/scan?etiquette=INF%2F014" to ReponseHttp(
                    200,
                    """{"id":"b1","etiquette":"INF/014","categorie":"audiovisuel","libelle":"Vidéoprojecteur","numero_serie":null,
                       "acquis_le":null,"lieu_libelle":"B12","etat":"en_service","version":1,"reservable":false,"prete":false}""",
                ),
                "POST /materiel/interventions" to ReponseHttp(
                    201,
                    """{"id":"i1","bien_id":"b1","lieu_libelle":null,"nature":"panne","urgence":"haute","description":"x",
                       "etat":"ouverte","version":1,"cree_le":"2027-03-01T08:00:00Z","mienne":true}""",
                ),
            ),
        )
        val c = ApiClient(FauxServeur.BASE, s, { "jeton" }, appli = "android/1.0.0 (build 1)", nouvelleCle = { "cle-1" })
        assertEquals("b1", c.bienParEtiquette("INF/014").id)
        val d = c.signalerMateriel(Materiel.corpsBien("b1", "panne", "haute", "x"))
        assertEquals("ouverte", d.etat)
        assertEquals("cle-1", s.recues.last().entetes["Idempotency-Key"])
    }
}
