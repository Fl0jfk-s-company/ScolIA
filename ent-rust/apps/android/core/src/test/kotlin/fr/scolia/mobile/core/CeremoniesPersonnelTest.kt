package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.Instant
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Cérémonies de remise côté personnel (socle 38, EX15 mobile). */
class CeremoniesPersonnelTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val ceremonies = """[
      {"id":"c3","titre":"Remise du brevet 2026","lieu":"Gymnase","a_lieu_le":"2026-10-10T16:00:00Z","etat":"tenue","invites":80},
      {"id":"c2","titre":"Remise du bac","lieu":null,"a_lieu_le":"2027-07-05T15:00:00Z","etat":"convoquee","invites":1},
      {"id":"c1","titre":"Remise du brevet","lieu":"Gymnase","a_lieu_le":"2027-06-28T16:30:00Z","etat":"preparee","invites":42}]"""

    @Test
    fun module_reserve_a_la_gestion_des_examens() {
        val gestion = listOf(Droit("examens.session_gerer", "etablissement"))
        assertTrue(Capacites.espacePour(me("administratif"), gestion).contient(CeremoniesPersonnel.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), gestion).contient(CeremoniesPersonnel.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), gestion).contient(CeremoniesPersonnel.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(CeremoniesPersonnel.MODULE))
    }

    @Test
    fun liste_les_prochaines_d_abord_puis_les_closes() = runTest {
        val s = FauxServeur(mapOf("GET /examens/ceremonies" to ReponseHttp(200, ceremonies)))
        val l = CeremoniesPersonnel.ordonner(client(s).ceremoniesPersonnel())
        assertEquals(listOf("c1", "c2", "c3"), l.map { it.id })
        assertEquals("28/06/2027 à 18:30 · Gymnase · 42 invités · En préparation", CeremoniesPersonnel.detail(l[0]))
        assertEquals("05/07/2027 à 17:00 · 1 invité · Convocations envoyées", CeremoniesPersonnel.detail(l[1]))
        assertEquals("Tenue", CeremoniesPersonnel.libelleEtat("tenue"))
    }

    @Test
    fun transitions_proposees_selon_l_etat() {
        assertEquals(listOf("convoquee", "annulee"), CeremoniesPersonnel.transitions("preparee").map { it.vers })
        assertEquals(listOf("tenue", "annulee"), CeremoniesPersonnel.transitions("convoquee").map { it.vers })
        assertTrue(CeremoniesPersonnel.transitions("tenue").isEmpty())
        assertTrue(CeremoniesPersonnel.transitions("annulee").isEmpty())
        assertTrue(CeremoniesPersonnel.transitions("preparee").all { it.confirmation.isNotBlank() }, "chaque transition se confirme")
    }

    @Test
    fun reponses_et_liste_sans_identite_des_exclus() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /examens/ceremonies/c1/reponses" to ReponsesJson(),
                "GET /examens/ceremonies/c1/liste" to ReponseHttp(
                    200,
                    """{"ceremonie_id":"c1","titre":"Remise du brevet","a_lieu_le":"2027-06-28T16:30:00Z","lignes":[{"eleve_id":"e1","nom":"Martin","prenom":"Luc"}],"non_listes":2}""",
                ),
            ),
        )
        val c = client(s)
        val r = c.reponsesCeremonie("c1")
        assertEquals("12 confirmée(s), 3 déclinée(s), 5 en attente, sur 20 invité(s)", CeremoniesPersonnel.resumeReponses(r))
        assertEquals(2, CeremoniesPersonnel.pointsDAttention(r).size)
        assertTrue(CeremoniesPersonnel.pointsDAttention(r.copy(accordsManquants = 0, oppositions = 0)).isEmpty())
        val l = c.listeCeremonie("c1")
        assertEquals("1 élève(s) sur la liste (2 non listé(s))", CeremoniesPersonnel.resumeListe(l))
        assertEquals("Luc Martin", CeremoniesPersonnel.nomComplet(l.lignes[0]))
    }

    private fun ReponsesJson() = ReponseHttp(
        200,
        """{"ceremonie_id":"c1","etat":"convoquee","invites":20,"confirmees":12,"declinees":3,"attendues":5,"accords_manquants":2,"oppositions":1}""",
    )

    @Test
    fun controles_de_la_creation() {
        val maintenant = Instant.parse("2027-01-01T00:00:00Z")
        assertEquals("Donne un titre à la cérémonie.", CeremoniesPersonnel.erreurCreation("  ", "", "28/06/2027", "16:30", maintenant))
        assertEquals("Date (jj/mm/aaaa) ou heure (hh:mm) illisible.", CeremoniesPersonnel.erreurCreation("Brevet", "", "2027-06-28", "16:30", maintenant))
        assertEquals("Date (jj/mm/aaaa) ou heure (hh:mm) illisible.", CeremoniesPersonnel.erreurCreation("Brevet", "", "28/06/2027", "25:00", maintenant))
        assertEquals("La date de la cérémonie est déjà passée.", CeremoniesPersonnel.erreurCreation("Brevet", "", "28/06/2026", "16:30", maintenant))
        assertEquals("Le titre et le lieu tiennent en 160 caractères.", CeremoniesPersonnel.erreurCreation("a".repeat(161), "", "28/06/2027", "16:30", maintenant))
        assertNull(CeremoniesPersonnel.erreurCreation("Remise du brevet", "Gymnase", "28/06/2027", "16:30", maintenant))
        val corps = CeremoniesPersonnel.corpsCreation("  Remise du brevet ", "  ", "28/06/2027", "9:05")
        assertEquals("Remise du brevet", corps.titre)
        assertNull(corps.lieu, "lieu vide : absent")
        assertEquals("2027-06-28T07:05:00Z", corps.aLieuLe, "heure de Paris (été) vers UTC")
        assertNotNull(CeremoniesPersonnel.instant("28/12/2027", "16:30"))
    }

    @Test
    fun envois_au_serveur_avec_cles_d_idempotence() = runTest {
        val s = FauxServeur(mapOf("POST /examens/ceremonies" to ReponseHttp(201, """{"id":"c9"}"""), "POST /examens/ceremonies/c9/etat" to ReponseHttp(204, "")))
        val c = client(s)
        val corps = CeremoniesPersonnel.corpsCreation("Remise", "Gymnase", "28/06/2027", "16:30")
        assertEquals("c9", c.creerCeremonie(corps, CeremoniesPersonnel.intentionCreation(corps)).id)
        c.changerEtatCeremonie("c9", "convoquee", CeremoniesPersonnel.intentionEtat("c9", "convoquee"))
        assertTrue(s.recues[0].corps!!.contains("\"a_lieu_le\":\"2027-06-28T14:30:00Z\""))
        assertTrue(s.recues[1].corps!!.contains("\"vers\":\"convoquee\""))
        assertEquals("exa-ceremonie-etat:c9:convoquee", s.recues[1].entetes["Idempotency-Key"])
    }
}
