using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;

namespace Rnwood.Smtp4dev.ApiModel
{
    public static class QueryableExtensions
    {
        /// <summary>
        /// Pages an <see cref="IQueryable{T}"/> so that counting and Skip/Take are executed by the
        /// database (COUNT + LIMIT/OFFSET) rather than by enumerating all rows in memory.
        /// <paramref name="selector"/> is applied in memory to the rows of the requested page only.
        /// </summary>
        public static PagedResult<TResult> GetPaged<TSource, TResult>(this IQueryable<TSource> query,
            int page, int pageSize, Func<TSource, TResult> selector) where TResult : class
        {
            var result = new PagedResult<TResult>
            {
                CurrentPage = page,
                PageSize = pageSize,
                RowCount = query.Count()
            };

            var pageCount = (double)result.RowCount / pageSize;
            result.PageCount = (int)Math.Ceiling(pageCount);

            // Negative values must not reach SQL: SQLite treats LIMIT -1 as "no limit", whereas the
            // previous in-memory Skip/Take skipped nothing and returned no rows.
            var skip = Math.Max(0, (page - 1) * pageSize);
            result.Results = query.Skip(skip).Take(Math.Max(0, pageSize)).AsEnumerable().Select(selector).ToList();

            return result;
        }
    }
}