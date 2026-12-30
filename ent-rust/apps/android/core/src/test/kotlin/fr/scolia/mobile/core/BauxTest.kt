package fr.scolia.mobile.core

import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals

class BauxTest {
    private val t0 = 1_800_000_000_000L

    private fun client(statutBail: Int, appels: MutableList<String>, purges: String = "[]") = ApiClient(
        "https://ecole.scolia.fr",
        { r ->
            appels += "${r.methode} ${r.url.substringAfter(".fr")}"
            when {
                r.url.endsWith("/mobile/baux") -> ReponseHttp(
                    statutBail,
                    """{"id":"b1","profil":"lecture","libelle":"x","sensibilite":"C2","expire_le":"2027-01-16T08:00:00Z"}""",
                )
                r.url.endsWith("/mobile/purges") -> ReponseHttp(200, purges)
                else -> ReponseHttp(204, "")
            }
        },
        { "jeton" },
    )

    @Test
    fun le_profil_suit_le_chemin() {
        assertEquals("appel.jour", Baux.profil("/appels/mes"))
        assertEquals("edt.jour", Baux.profil("/eleves/1/edt?jour=1"))
        assertEquals("aujourdhui.lecture", Baux.profil("/portail/aujourdhui"))
        assertEquals("lecture", Baux.profil("/notes"))
    }

    @Test
    fun une_seule_demande_par_profil_puis_memoire() = runBlocking {
        val appels = mutableListOf<String>()
        val baux = Baux(client(201, appels)) { t0 }
        val a = baux.autorisation("/notes")
        baux.autorisation("/devoirs")
        assertEquals(Autorisation.Jusqua(java.time.Instant.parse("2027-01-16T08:00:00Z").toEpochMilli()), a)
        assertEquals(1, appels.size)
    }

    @Test
    fun un_profil_interdit_n_est_pas_garde() = runBlocking {
        val appels = mutableListOf<String>()
        assertEquals(Autorisation.Interdite, Baux(client(422, appels)) { t0 }.autorisation("/notes"))
        assertEquals(Autorisation.Inconnue, Baux(client(500, appels)) { t0 }.autorisation("/notes"))
    }

    @Test
    fun les_ordres_effacent_avant_de_confirmer() = runBlocking {
        val appels = mutableListOf<String>()
        val c = client(201, appels, """[{"id":"o1","motif":"securite"}]""")
        val n = Baux.executerPurges(c) { appels += "EFFACE" }
        assertEquals(1, n)
        assertEquals(listOf("GET /mobile/purges", "EFFACE", "POST /mobile/purges/o1/confirmation"), appels)
    }
}
